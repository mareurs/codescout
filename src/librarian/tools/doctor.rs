//! Doctor — catalog-drift, statement-validity, bug-record and augmentation checks.
//!
//! Read-only invariant checks against the librarian catalog. Surfaces drift
//! the moment it lands instead of when it cascades into downstream query
//! failures (e.g. rounds 5–9 of the forward-slash saga, where the symptom
//! was `LIKE` patterns returning empty sets rather than the catalog
//! flagging its own corruption).
//!
//! Checks (MVP):
//!
//! 1. `abs_path_must_be_absolute` — the schema declares
//!    `abs_path TEXT NOT NULL UNIQUE` but does not enforce absoluteness.
//!    Pre-#66 code paths stored relative strings in some rows; the doctor
//!    surfaces them so they can be migrated (or evicted via `reindex`)
//!    rather than masquerading as `missing_file` false positives.
//!    Discovered in the live-catalog smoke test after the #69 commit.
//! 2. `backslash_in_abs_path` — `artifact.abs_path` must contain only `/`
//!    separators. After the [`crate::util::fs::RepoPath`] newtype migration,
//!    every write goes through `to_forward_slash` — any backslash row is
//!    pre-migration drift.
//! 3. `ads_colon_in_abs_path` — no colon outside the optional Windows
//!    drive-letter prefix (`[a-zA-Z]:/`). Defends against the NTFS alternate
//!    data stream `foo.txt:hidden` shape (Ibex S-2 in rounds 3–8 review).
//! 4. `dotdot_segment_in_abs_path` — no segment is exactly `..`. Catches
//!    path-escape strings, whatever wrote the row.
//! 5. `missing_file` — every `artifact.abs_path` must exist on disk
//!    (`Path::exists()`). Catches rows orphaned by `git rm` /
//!    out-of-band file moves that bypassed `reindex`.
//! 6. `backslash_in_git_root` — `commits.git_root` carries paths too;
//!    the same forward-slash invariant applies (commits.rs writes via
//!    `RepoPath::from_path(...).into_string()` post-#66).
//! 7. `abs_path_outside_managed_roots` — every `artifact.abs_path` must
//!    resolve under some managed root, i.e. the precondition
//!    `doc(move)` / `doc(delete)` enforce via `containing_root`.
//!    Added after WIN-30, where that resolution silently failed for every
//!    row on Windows and no existing check could see it: the catalog stores
//!    `//?/C:/...` while `current_project` holds `\\?\C:\...`, and
//!    `check_backslash` was enforcing the very forward-slash form that broke
//!    the comparison. A firing row may simply belong to another workspace,
//!    so the detail names the roots tried. Skipped when no roots are
//!    configured, and for rows already flagged by
//!    `abs_path_must_be_absolute`.
//! 8. `declared_root_missing` — every `[[project]]` in `.codescout/workspace.toml`
//!    must declare a `root` that resolves to a directory under the root owning
//!    that file. The only check here that reads config rather than catalog, and
//!    the only defect class that is unreviewable by construction: the file is
//!    gitignored, so a wrong root reaches no diff. Added after a mis-rooted
//!    config declared eight sibling repos as sub-projects for a month while
//!    `activate` kept reporting the real tree. Skipped, loudly, in a linked
//!    worktree — see `scan_declared_project_roots`.
//! 9. `terminal_status_with_caveat` — a bug file whose `status` is terminal and
//!    whose `unverified:` field is non-empty. The reader half of the `unverified:`
//!    convention: authors write the caveat, the canonical triage query filters on
//!    `status`, and every caveated record has a terminal one by construction — so
//!    without this the field only moved the problem from prose into frontmatter.
//!    Archived files are included on purpose; see `scan_terminal_status_with_caveat`.
//! 10. `archived_fix_sha_unresolvable` — a bug file whose DECLARED fix SHA no
//!     longer names an object in this repo. Scans only the structured
//!     `## Fix provenance` triple (54 of 350 archived files); freeform prose is
//!     skipped rather than swept, because sampled prose names reproduction
//!     commits and an explicitly exonerated suspect. Coverage is reported so a
//!     clean result cannot be read as "all archived fixes resolve".
//!
//! Deferred to a follow-up: NFC unicode normalization, orphan
//! `artifact_augmentation` rows (the FK already cascades on artifact
//! deletion, but a defensive check would catch FK-constraint disabled
//! corruption).
//!
//! The default scan is read-only. The one opt-in `fix`, `export_augmentations`, writes a
//! committed sidecar for each augmentation in scope; it is a dry run until `confirm=true`.
//! Output is a JSON report with `violations` + `summary` (per-check counts,
//! plus `total` / `defects` / `informational` — `defects` is the one a gate
//! acts on); a fix run returns its own counts instead.

use std::path::{Path, PathBuf};

use anyhow::Result;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::librarian::{current_project, ids};

use super::derived_read::DocNames;
use super::{LibrarianRecoverableError, ToolContext};

mod population;
mod scope;

use population::{read_derived_checks, DerivedChecks, DerivedDoc, DocSource, ScanDoc};

/// Declares every check `doctor` can emit, generating the enum and its `ALL`
/// list from ONE list so the two cannot drift apart.
///
/// **The wire string is pinned beside its variant on purpose, never derived
/// from the variant name.** These strings are this tool's public vocabulary:
/// `docs/issues/`, `docs/PROBES.md` and the augmentation sidecars name
/// checks like `augmentation_declared_but_absent` in prose, and readers match
/// on them in `doctor`'s JSON. Deriving the string from the identifier would
/// make a variant rename a silent breaking change to that vocabulary —
/// compiler-clean, because nothing outside this crate is typed against it.
/// Pinned, a rename is visible in the diff as a changed literal.
macro_rules! declare_checks {
    ($($variant:ident => $name:literal),+ $(,)?) => {
        /// Every check name `doctor` can emit.
        ///
        /// This exists because a hand-maintained enumeration was tried here
        /// before, in `Violation`'s own doc comment, and went stale by three of
        /// eight with nobody noticing — see that comment. The lesson is not
        /// "a list is wrong" but "a *hand-maintained* list is wrong": the
        /// adjective is the whole finding, and this macro drops it by
        /// generating `ALL` from the same arms as the variants.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Check {
            $(
                #[allow(missing_docs)]
                $variant
            ),+
        }

        impl Check {
            /// Every variant, generated from the same macro arms as the enum
            /// itself — adding a check adds it here with no second edit.
            pub const ALL: &'static [Check] = &[$(Check::$variant),+];

            /// The wire name, as it appears in `doctor`'s JSON.
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Check::$variant => $name),+
                }
            }

            /// Resolve a wire name back to its variant. `None` means the name
            /// is not a declared check — which `Violation::new` treats as a
            /// programming error rather than data.
            pub fn from_wire(name: &str) -> Option<Check> {
                match name {
                    $($name => Some(Check::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

/// How many of these rows are **defects** — `summary.defects`, and the number
/// `codescout doctor --fail-on-violations` gates on.
///
/// A free function rather than an inline `filter().count()` inside `call()` so a test
/// can run the real scan, feed it the real `Violation`s and assert on the real
/// predicate. Inlined, the only reachable assertion would have been about a
/// hand-written summary object — a second implementation asserting about itself.
pub fn defect_count(violations: &[Violation]) -> usize {
    violations
        .iter()
        .filter(|v| !Check::from_wire(&v.check).is_some_and(Check::is_informational))
        .count()
}

impl Check {
    /// Whether this check exists only on the derived path (E4d-R10): it reads the checkout's
    /// derived `problem` table, so a run that did not read a checkout's derived index has not run
    /// it there. The check is a `summary.by_check` key when it ran on at least one checkout (`0`
    /// means it ran and found nothing); otherwise it is in `summary.not_run`.
    ///
    /// Both are defects (neither is in [`Check::is_informational`]): a key two documents hold
    /// names neither alone, and a file name that gives no key leaves the document unaddressable by
    /// one.
    pub(super) fn is_derived_path_only(self) -> bool {
        matches!(self, Check::DuplicateKey | Check::InvalidKey)
    }

    /// Whether this check reads the old catalog's document rows (`abs_path`, `file_sha256`,
    /// `status`, the frontmatter id against the row's id), so it is `not_run` on a checkout
    /// whose rows are no longer kept (E6b-R20, `row_upkeep::old_rows_maintained`): its rows
    /// there are stale, and a stale row is not a defect of the checkout. The scans skip the rows
    /// under such a checkout for these checks only ([`scope::DoctorScope::skip_row_upkeep_under`]);
    /// the params, augmentation, registration, commit and vector checks keep running, because
    /// their state still lives in the catalog. Such a check is a `by_check` key when it ran on at
    /// least one checkout.
    pub(super) fn is_row_upkeep(self) -> bool {
        matches!(
            self,
            Check::AbsPathMustBeAbsolute
                | Check::BackslashInAbsPath
                | Check::AdsColonInAbsPath
                | Check::DotdotSegmentInAbsPath
                | Check::AbsPathOutsideManagedRoots
                | Check::MissingFile
                | Check::RowBehindFile
                | Check::FrontmatterIdMismatch
                | Check::FrontmatterIdIsNotACatalogId
                | Check::FrontmatterStatusMismatch
        )
    }

    /// Whether this check reports something that is **not a defect**.
    ///
    /// `Violation` has no severity axis and deliberately still does not: its serialized
    /// shape is read by other consumers, so the informational/defect split lives here,
    /// beside the check names, rather than as a new field on every row.
    ///
    /// Two checks qualify today.
    ///
    /// `claim_held_by_live_session` fires on the feature's *success* state — a bug
    /// correctly claimed by a session that is still running — and exists only to carry
    /// the paste-ready `SendMessage` address. Counting it as drift made `codescout doctor
    /// --fail-on-violations` exit 1 on a healthy repo, i.e. the gate reporting the
    /// intended outcome as a failure.
    ///
    /// `claim_unresolvable_here` fires when a `taken` bug's claimant sessionId resolves
    /// in none of the registries visible on this host — the ordinary case on a second
    /// machine, a CI runner, or a container, where the claim may be held by a live
    /// session whose registry this checkout cannot see. No edit to this repo can resolve
    /// that session, so it is not this repo's defect to report as one — per the design
    /// (`docs/superpowers/plans/2026-09-02-bug-claim-liveness-design.md` § *Three buckets,
    /// not two*), the row still fires and still names the scope it searched; only the
    /// exit code changes. The counter-argument — an unresolvable claim has a local
    /// remedy, demote it if abandoned — is real but conditional: it requires the reader
    /// to go check another host first, which is the tell for informational rather than
    /// defect.
    ///
    /// `claim_held_by_dead_session` (this host resolved the sessionId and found the
    /// process gone) and `claim_without_claimant` (the record itself is malformed) both
    /// stay defects: this host can already tell the claim is stale or broken, and fixing
    /// either is a local, repo-internal edit — the opposite of the bar above.
    ///
    /// `retired_object_still_present` fires when an object a past migration RETIRED is back
    /// in the catalog — an older binary re-created it from `schema.sql`'s
    /// `CREATE ... IF NOT EXISTS` bootstrap, and the migration is one-shot so nothing drops
    /// it again. It meets the bar on both halves: the row opens with `informational:`, and
    /// there is no edit to this repo that makes it stop firing — the repair is a `DROP`
    /// against a machine-local database, which the next open from an older binary undoes.
    /// Deliberately NOT a defect even though the remedy is local and needs no other host,
    /// which is the one place it differs from `claim_unresolvable_here`: mixed binary
    /// versions on one catalog are routine on a development checkout and absent on a stable
    /// install, so gating on it would exit 1 for exactly the population that has the
    /// condition and never for the one that does not.
    /// (`docs/issues/2026-09-15-a-one-shot-migrations-drop-is-undone-by-an-older-binarys-if-not-exists-bootstrap.md`)
    ///
    /// Adding a variant here silently changes two published numbers (`summary.defects`
    /// and the CLI's exit code), and neither the compiler nor
    /// `summary_total_partitions_by_check` can notice — `total` still partitions
    /// `by_check` either way. So the bar is the one each check above meets: the emitted
    /// row's own first word tells a reader it is not a defect, and there is no edit to
    /// the repo that would make it stop firing.
    ///
    /// `open_bug_under_live_edit` fires when a live bug is cited from a source file with
    /// **uncommitted changes** — the working-tree complement of `open_bug_cited_from_source`,
    /// which suppresses exactly this set as its false-positive class 1. It meets the bar the
    /// same way `claim_unresolvable_here` does, and for that check's reason rather than by
    /// analogy: **the remedy is not an edit this reader can make.** The party who should mark
    /// the record `taken` is the session holding the uncommitted work, and a reader claiming
    /// it on their behalf would be claiming work that is not theirs — so the row sends you to
    /// ask, exactly as an unresolvable claim sends you to check another host. Counting it as
    /// drift would also exit 1 for precisely the population that has the condition — a shared
    /// checkout with anyone mid-fix — and never for a solo one, which is the
    /// `claim_held_by_live_session` mistake restated one check along.
    pub fn is_informational(self) -> bool {
        matches!(
            self,
            Check::ClaimHeldByLiveSession
                | Check::ClaimUnresolvableHere
                | Check::OpenBugUnderLiveEdit
                | Check::RetiredObjectStillPresent
        )
    }

    /// Whether this check's `admit()` call site passes a genuine artifact id as its
    /// `id` argument — the precondition for Task 7's cited-from-here relevance
    /// exemption to mean anything. An explicit, enumerated allow-list rather than a
    /// `!= Check::CitedPrefixWithNoDefiner` deny-list (2026-09-09 review round 1,
    /// Minor 8, promoted): the deny form is ALSO true for `None` — an unrecognized
    /// wire name — so a call site naming a check that does not exist yet would get
    /// the exemption automatically, silently, and the `debug_assert!` in `admit`
    /// that would otherwise catch an undeclared name compiles out entirely in
    /// release builds. Tasks 8-9 are about to add more `admit` call sites; the safe
    /// polarity is the one where a NEW check must opt in here deliberately, not the
    /// one where it opts in by omission.
    ///
    /// `CitedPrefixWithNoDefiner` is one exclusion, and it stays excluded for the
    /// reason `admit`'s own doc comment gives: it is a per-PREFIX check with no
    /// owning row, so its `id` is a namespace prefix, never an artifact id —
    /// looking that up in `cited_from_here` (which holds artifact ids) would be a
    /// category error, not merely a guaranteed miss.
    ///
    /// **Relevance SURFACES a finding; it must never AUTHORIZE a mutation** (2026-09-09
    /// whole-branch review round 2, C1: read-membership and mutation-authority are different
    /// questions, and this list only answers the first one). A future `Check` variant whose
    /// `fix=` mode writes — not merely reports — must be excluded here even if its
    /// `id`/`abs_path` pair is a perfectly genuine artifact reference, because
    /// genuineness was never the risk; the write was.
    ///
    /// **`RowBehindFile` is INCLUDED, added 2026-09-16 with the check, and the guard is
    /// what forced the decision rather than letting it default.** It gates through
    /// `scan_artifact_paths`'s dynamic `scope.admit(&v.check, ...)` site on its own
    /// finding's real `(id, abs_path)` — the same site as `MissingFile` — so the
    /// precondition this list is about holds for it. It clears the mutation-authority
    /// ruling trivially: it has no `fix=` mode and writes nothing, so surfacing it can
    /// authorize nothing.
    ///
    /// Every other declared check is assumed to pass its own finding's artifact id
    /// as `id` — that claim was **unverified** as of Task 8 for 10 of the 37
    /// members here: `AbsPathMustBeAbsolute`, `AdsColonInAbsPath`,
    /// `BackslashInAbsPath`, `BackslashInGitRoot`, `DeclaredRootMissing`,
    /// `DotdotSegmentInAbsPath`, `MissingFile`, `PrematureArchiveCitation`,
    /// `SidecarShapeDrift`, and `SidecarUnparseable` called `.admit(...)` nowhere
    /// in this file at the time, so there was no call site to read for any of
    /// them (Task 8 re-verification of a Task 7 claim that had said every member
    /// was "confirmed by reading each of this file's `.admit(...)` call sites,
    /// not assumed").
    ///
    /// **C3 (2026-09-09 whole-branch review round 2) closed that gap for 8 of the
    /// 10 — membership on THIS list is now LIVE, not inert, for them.**
    /// `AbsPathMustBeAbsolute`, `AdsColonInAbsPath`, `BackslashInAbsPath`,
    /// `DotdotSegmentInAbsPath` and `MissingFile` gate through
    /// `scan_artifact_paths`'s dynamic `scope.admit(&v.check, ...)` site;
    /// `BackslashInGitRoot`, `PrematureArchiveCitation` and `SidecarShapeDrift`
    /// each gate at their own literal call site. All eight now call `.admit(...)`
    /// on their own finding's real `(id, abs_path)`, so this list's exemption
    /// applies to a verified claim for them.
    ///
    /// **The remaining two stay genuinely inert, for different structural
    /// reasons.** `DeclaredRootMissing` never calls `.admit(...)` at all —
    /// `scan_declared_project_roots` takes no `DoctorScope` — so it needs no
    /// exemption from THIS list to begin with; see its own EXEMPT entry in
    /// `every_declared_check_is_scope_gated_or_a_named_exemption` for why.
    /// `SidecarUnparseable` calls `.admit(...)` too, but always under the literal
    /// name `"sidecar_shape_drift"` — `scan_sidecar_shape_drift` never passes the
    /// string `"sidecar_unparseable"` to `admit`, so `Check::SidecarUnparseable`'s
    /// own membership here is never read. Nothing here relies on a verification
    /// that does not happen for either of these two, but a future reader should
    /// not either.
    pub(super) fn admits_relevance_exemption(self) -> bool {
        matches!(
            self,
            Check::AbsPathMustBeAbsolute
                | Check::AbsPathOutsideManagedRoots
                | Check::AdsColonInAbsPath
                | Check::ArchivedFixShaUnresolvable
                | Check::AugmentationDeclarationUnparseable
                | Check::AugmentationDeclaredButAbsent
                | Check::BackslashInAbsPath
                | Check::BackslashInGitRoot
                | Check::ClaimHeldByDeadSession
                | Check::ClaimHeldByLiveSession
                | Check::ClaimUnresolvableHere
                | Check::ClaimWithoutClaimant
                | Check::DeclaredRootMissing
                | Check::DotdotSegmentInAbsPath
                | Check::EntryCitedFromOutsideButUndeclared
                | Check::EntryConditionalPastDue
                | Check::EntryDatedStale
                | Check::EntryDefinedTwice
                | Check::EntryPrefixDeclaredTwice
                | Check::FixAnchorMissingPatchId
                | Check::FrontmatterIdIsNotACatalogId
                | Check::FrontmatterIdMismatch
                | Check::FrontmatterStatusMismatch
                | Check::MissingFile
                | Check::NonTerminalStatusWithFixAnchor
                | Check::OpenBugCitedFromSource
                | Check::OpenBugUnderLiveEdit
                | Check::PrematureArchiveCitation
                | Check::RowBehindFile
                | Check::SidecarShapeDrift
                | Check::SidecarUnparseable
                | Check::TerminalStatusWithCaveat
                | Check::TerminalStatusWithoutFixAnchor
                | Check::UnterminatedFence
                | Check::ValidityUnparseable
        )
    }
}

declare_checks! {
    AbsPathMustBeAbsolute => "abs_path_must_be_absolute",
    AbsPathOutsideManagedRoots => "abs_path_outside_managed_roots",
    AdsColonInAbsPath => "ads_colon_in_abs_path",
    ArchivedFixShaUnresolvable => "archived_fix_sha_unresolvable",
    AugmentationDeclarationUnparseable => "augmentation_declaration_unparseable",
    AugmentationDeclaredButAbsent => "augmentation_declared_but_absent",
    BackslashInAbsPath => "backslash_in_abs_path",
    BackslashInGitRoot => "backslash_in_git_root",
    CitedPrefixWithNoDefiner => "cited_prefix_with_no_definer",
    ClaimHeldByDeadSession => "claim_held_by_dead_session",
    ClaimHeldByLiveSession => "claim_held_by_live_session",
    ClaimUnresolvableHere => "claim_unresolvable_here",
    ClaimWithoutClaimant => "claim_without_claimant",
    DeclaredRootMissing => "declared_root_missing",
    DotdotSegmentInAbsPath => "dotdot_segment_in_abs_path",
    DuplicateKey => "duplicate_key",
    EntryCitedFromOutsideButUndeclared => "entry_cited_from_outside_but_undeclared",
    EntryConditionalPastDue => "entry_conditional_past_due",
    EntryDatedStale => "entry_dated_stale",
    EntryDefinedTwice => "entry_defined_twice",
    EntryPrefixDeclaredTwice => "entry_prefix_declared_twice",
    FixAnchorMissingPatchId => "fix_anchor_missing_patch_id",
    FrontmatterIdIsNotACatalogId => "frontmatter_id_is_not_a_catalog_id",
    FrontmatterIdMismatch => "frontmatter_id_mismatch",
    FrontmatterStatusMismatch => "frontmatter_status_mismatch",
    InvalidKey => "invalid_key",
    MissingFile => "missing_file",
    NonTerminalStatusWithFixAnchor => "non_terminal_status_with_fix_anchor",
    OpenBugCitedFromSource => "open_bug_cited_from_source",
    OpenBugUnderLiveEdit => "open_bug_under_live_edit",
    PrematureArchiveCitation => "premature_archive_citation",
    RetiredObjectStillPresent => "retired_object_still_present",
    RowBehindFile => "row_behind_file",
    SidecarShapeDrift => "sidecar_shape_drift",
    SidecarUnparseable => "sidecar_unparseable",
    TerminalStatusWithCaveat => "terminal_status_with_caveat",
    TerminalStatusWithoutFixAnchor => "terminal_status_without_fix_anchor",
    UnregisteredWorktreeDir => "unregistered_worktree_dir",
    UnterminatedFence => "unterminated_fence",
    ValidityUnparseable => "validity_unparseable",
}

/// One violation of a doctor invariant.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Violation {
    /// Which check fired.
    ///
    /// Deliberately not enumerated here: this list named eight checks and had gone
    /// stale by three (`snapshot_drift`, `ledger_defines_nothing`,
    /// `entry_without_definition`) before anyone noticed, because nothing gates a doc
    /// comment against the `scan_*` functions that emit these strings. The authoritative
    /// set is the `Violation::new` call sites — every `scan_*` function in this module
    /// documents its own check names on itself.
    pub check: String,
    /// The artifact id that owns the violating row, when applicable.
    /// `None` for table-wide checks (e.g. `commits.git_root` has no
    /// artifact_id).
    pub artifact_id: Option<String>,
    /// The path string that triggered the violation.
    pub path: String,
    /// Human-readable detail (position of the offending byte, segment,
    /// etc.). Empty string when the check name alone is sufficient.
    pub detail: String,
    /// The key that names the document, on a row about a derived document (E4d-R3); absent on every
    /// catalog-only row, so those serialize byte for byte as they did before the
    /// field existed. `Deserialize` is derived too, hence the `default`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The member checkout `path` is relative to, on a derived-path row about a document of a
    /// checkout other than the session's own (the main checkout of a linked-worktree session, an
    /// umbrella member; E4d Task 3c), by the name `summary.served` gives it. Absent on every other
    /// row, so those serialize as they did before the field existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout: Option<String>,
}

impl Violation {
    fn new(
        check: &str,
        artifact_id: Option<String>,
        path: impl Into<String>,
        detail: impl Into<String>,
    ) -> Self {
        // A name no `Check` variant declares is a programming error, not data:
        // it would be counted in `by_check` but absent from the seeded set, so
        // the report would silently carry a check the registry does not know.
        // Debug-only, so it fires across the test suite — every `scan_*` with a
        // test that makes it fire is gated — and costs nothing in release.
        debug_assert!(
            Check::from_wire(check).is_some(),
            "undeclared doctor check name {check:?} — add it to declare_checks! \
             or by_check will not seed it"
        );
        Self {
            check: check.into(),
            artifact_id,
            path: path.into(),
            detail: detail.into(),
            key: None,
            checkout: None,
        }
    }

    /// A row of the derived path about the document `names` stands for: the one adapter from a
    /// [`DocNames`] and the old id (`OldIds::id_for`) to the three naming fields (E4d-R3).
    /// `path` is the repo-relative `rel_path`, `key` the document's key (`None` when the file
    /// name gives none), and `artifact_id` the old id exactly where
    /// [`DocNames::session_key`] says the key cannot address the document: a key `None`, shared
    /// ([`DocNames::shared`]), of another repository ([`DocNames::foreign`]) or unconfirmed
    /// ([`DocNames::unsure`]).
    ///
    /// Not [`DocNames::put`], which edits a JSON map under the key names of `get` and `find`
    /// (`rel_path`, no `path`); these rows are typed.
    pub(super) fn derived(
        check: &str,
        names: &DocNames,
        old_id: &str,
        detail: impl Into<String>,
    ) -> Self {
        let mut row = Self::new(
            check,
            names.session_key().is_none().then(|| old_id.to_owned()),
            names.rel_path.clone(),
            detail,
        );
        row.key = names.key.clone();
        row
    }

    /// This row, its `path` relative to the member checkout `checkout` names (`None`: the
    /// session's own checkout, or a catalog row).
    pub(super) fn in_checkout(mut self, checkout: Option<String>) -> Self {
        self.checkout = checkout;
        self
    }
}

/// Every argument `doctor` accepts, typed.
///
/// Typed rather than read through `args.get(...)`: the untyped form is what let a
/// declared `scope` be discarded in silence (`33e740960f758b6d`), and it is what
/// exempted `fix`/`offset` from the `librarian.rs` param probe — an exemption whose
/// own comment predicted this bug in writing.
///
/// `#[serde(default)]` on every field, and NO `deny_unknown_fields`: the librarian
/// tool has one flat schema shared by 11 actions, so `doctor` legitimately receives
/// sibling actions' params. Denying unknown fields here would refuse
/// schema-conformant calls.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Args {
    scope: Option<super::scope::Scope>,
    fix: Option<String>,
    confirm: bool,
    root: Option<String>,
    limit: Option<usize>,
    offset: Option<usize>,
}

/// The row-grain checks whose `scan_*` function calls `DoctorScope::admit` in its own row
/// loop (Task 4) and folds its scoped-out sub-map into `catalog_health.row_checks_scoped_by_project`
/// — the single source of truth for both the fold loop and the hint legend below, so the two
/// can never name a different set (2026-09-09 review, Important 2 / Minor 7). One row-grain
/// check is deliberately absent: `abs_path_outside_managed_roots` folds into its own
/// dedicated `outside_scope_refused_by_project` map instead (see the comment at the fold
/// site).
/// `row_checks_scoped_by_project_covers_every_admitting_check` below guards
/// this array against falling behind a new `scope.admit(...)` call site.
///
/// **When adding a check here, check whether its scan function emits more than one
/// check name (2026-09-09 review round 2, Open 1).** A single scan whose several
/// outputs scope differently is a trap for whoever assumes gating one gates all of
/// them — `scan_augmentation_declared_but_absent` is exactly this shape, with two
/// separate `scope.admit(...)` call sites for `augmentation_declared_but_absent`
/// and `augmentation_declaration_unparseable` that must each be added here (and
/// gated) independently; see the comment at that function's second admit site for
/// the full reasoning, kept there too because the reader gating a call site and the
/// reader adding a row here are different audiences. `scan_claim_liveness` (Task 5)
/// is the same trap at four sites rather than two: one row loop, one branch per
/// resolved liveness outcome, four independently-gated `scope.admit(...)` calls and
/// four rows here (`ClaimWithoutClaimant`, `ClaimHeldByLiveSession`,
/// `ClaimHeldByDeadSession`, `ClaimUnresolvableHere`) — see the comment at that
/// scan's first admit site for why a single shared gate was rejected.
///
/// **Membership is by CHECK NAME rather than by scan, and that is load-bearing rather
/// than incidental.** `frontmatter_id_mismatch` and `frontmatter_id_is_not_a_catalog_id`
/// are emitted from inside [`scan_artifact_paths`]' row loop, a scan that must NOT be
/// scoped wholesale — it owns `outside_roots_by_project`. A per-scan gate cannot express "these
/// two names from that scan, and nothing else it emits".
///
/// Typed as [`Check`] rather than `&[&str]` so a renamed variant is a compile error here
/// instead of a string that silently stops matching and un-scopes its check.
///
/// The two paragraphs above, and the per-member measurements below, are ported from the
/// parallel `SCOPED_ROW_CHECKS` array that `experiments` grew for this same purpose while
/// this branch was open (`b057cc6d`, merged 2026-09-10). That array reached the same
/// conclusion from a `retain()` filter rather than an `admit()` gate and held the first 11
/// of these members; it was removed in the merge, and this is the surviving copy of
/// everything it knew.
const ROW_GRAIN_SCOPED_CHECKS: &[Check] = &[
    Check::FrontmatterIdMismatch,
    Check::FrontmatterIdIsNotACatalogId,
    Check::FrontmatterStatusMismatch,
    Check::EntryDefinedTwice,
    // Row grain: one finding per declaring artifact, admitted by that artifact's own id.
    Check::EntryPrefixDeclaredTwice,
    Check::TerminalStatusWithCaveat,
    // On structure rather than on a sighting: `augmentation_declared_but_absent`'s repair
    // (`fix=export_augmentations`) already refuses to cross a root, so its report is the
    // wider of the pair.
    Check::AugmentationDeclaredButAbsent,
    Check::AugmentationDeclarationUnparseable,
    Check::ArchivedFixShaUnresolvable,
    Check::TerminalStatusWithoutFixAnchor,
    // Added with the check itself, as a sibling of the line above: same scan, same population,
    // same `(id, abs_path)` admitted — it only names the SHA-without-patch-id state apart.
    Check::FixAnchorMissingPatchId,
    Check::NonTerminalStatusWithFixAnchor,
    Check::OpenBugCitedFromSource,
    // Added 2026-09-16 with the check itself. It shares `scan_open_bug_cited_from_source`'s
    // population exactly, so it must share its scoping: a row refused for one is refused for
    // the other, and a counter naming only one of them under-reports the refusal.
    Check::OpenBugUnderLiveEdit,
    Check::UnterminatedFence,
    Check::ClaimWithoutClaimant,
    Check::ClaimHeldByLiveSession,
    Check::ClaimHeldByDeadSession,
    Check::ClaimUnresolvableHere,
    // 2026-09-09 whole-branch review round 2, C3 (Critical): these eight were the
    // unconditionally-pushed checks the review named — five from `scan_artifact_paths`
    // (dynamic `scope.admit(&v.check, ...)` call site, so `row_checks_scoped_by_project_
    // covers_every_admitting_check`'s literal-string regex cannot see them; they are
    // added here by hand, same as the two pre-existing `frontmatter_id_*` names that
    // share that same dynamic site) plus `backslash_in_git_root`, `premature_archive_
    // citation` and `sidecar_shape_drift` (each its own literal call site, so that test
    // does catch a future regression on those three specifically). Omitting any of the
    // eight from this array would not fail to compile or fail any prior test — the row
    // would scope out silently and vanish from both the fold loop and the hint legend,
    // exactly the false negative this array exists to prevent. See
    // `every_declared_check_is_scope_gated_or_a_named_exemption` for the broader,
    // `Check::ALL`-keyed guard that covers these five dynamic-site names too.
    Check::AbsPathMustBeAbsolute,
    Check::BackslashInAbsPath,
    Check::AdsColonInAbsPath,
    Check::DotdotSegmentInAbsPath,
    Check::MissingFile,
    // Added 2026-09-16 with the check itself, on a SIGHTING rather than on structure.
    // Measured against the live catalog that day: 124 of 4,944 rows diverge, and 118 of
    // those 124 belong to other repos this catalog has indexed. Inside codescout the
    // figure is 6 of 1,712. Unscoped, the check publishes a worklist that is 95% another
    // developer's — the exact failure the 2026-08-27 bug left its instruction about.
    Check::RowBehindFile,
    Check::BackslashInGitRoot,
    Check::PrematureArchiveCitation,
    Check::SidecarShapeDrift,
];

/// Objects a past migration **retired** — dropped meaning to stay dropped — paired with
/// the schema version that dropped them.
///
/// **Retirement, not rebuild-in-place, and the distinction is the whole list.** Every other
/// `DROP` in the migration ladder is half of a table rebuild: `DROP TABLE events` followed
/// by `ALTER TABLE events_new RENAME TO events`, and the same shape for `artifact` and
/// `commits`. Those objects come back by design inside the same transaction, so an older
/// binary re-creating them is a no-op. Deriving this list by grepping the ladder for `DROP`
/// would therefore report four objects where one is meant — which is why it is a literal
/// here, and why `retirement_list_covers_every_retirement_drop` derives the population from
/// source and asserts this list equals it, rather than asking the next author to remember.
///
/// Why the check this feeds exists at all:
/// `docs/issues/archive/2026-09-15-a-one-shot-migrations-drop-is-undone-by-an-older-binarys-if-not-exists-bootstrap.md`.
/// `schema.sql` runs on EVERY catalog open under `CREATE ... IF NOT EXISTS`, a shape that
/// cannot distinguish *missing because this database is new* from *missing because a
/// migration deliberately removed it* — so a binary built before the retirement re-creates
/// the object, and a one-shot migration never drops it again.
const RETIREMENTS: &[(i64, &str)] = &[
    // Schema v13 (`cbbfb7be`) retired the v1 sqlite-vec table and its cascade trigger once
    // chunk-grain retrieval had moved every writer and the KNN query to `artifact_vec_v2`.
    (13, "artifact_vec"),
    (13, "artifact_vec_cascade_delete"),
];

/// Objects a past retirement dropped that are present again in this catalog.
///
/// Catalog-grain rather than row-grain: it reads `schema_version` and `sqlite_master`, and
/// emits `id: None` with the catalog's own path. There is no artifact, no repo and no
/// project in the finding, which is why it is a named `EXEMPT` entry in
/// `every_declared_check_is_scope_gated_or_a_named_exemption` rather than a member of
/// `ROW_GRAIN_SCOPED_CHECKS`.
///
/// **The subject is derived from the connection, not passed in.** `PRAGMA database_list`
/// names the file this very handle is attached to, so the row cannot name a database other
/// than the one it read — a caller-supplied path would be a belief about which catalog was
/// open, and this whole check exists because a record and the state it describes drifted
/// apart.
///
/// **Informational, on the bar `Check::is_informational` states** — there is no edit to
/// this repo that makes it stop firing, because the repair is a `DROP` against a
/// machine-local database.
fn scan_retired_objects(conn: &rusqlite::Connection) -> Result<Vec<Violation>> {
    // A catalog with no `schema_version` row has never been migrated, so nothing has been
    // retired from it and every object in it is there by bootstrap. Returning empty is the
    // honest answer; treating a missing table as version 0 would say the same thing more
    // obscurely.
    let applied: i64 = match conn.query_row("SELECT MAX(version) FROM schema_version", [], |r| {
        r.get::<_, Option<i64>>(0)
    }) {
        Ok(Some(v)) => v,
        Ok(None) | Err(_) => return Ok(Vec::new()),
    };

    // `PRAGMA database_list` reports an empty file for `:memory:`; say so rather than
    // emitting an empty path field that reads as a missing value.
    let db_display: String = conn
        .query_row(
            "SELECT file FROM pragma_database_list WHERE name = 'main'",
            [],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "<in-memory catalog>".to_string());

    let mut out = Vec::new();
    for (version, object) in RETIREMENTS {
        if applied < *version {
            continue;
        }
        let present: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name = ?1",
            rusqlite::params![object],
            |r| r.get(0),
        )?;
        if present == 0 {
            continue;
        }
        out.push(Violation::new(
            Check::RetiredObjectStillPresent.as_str(),
            None,
            db_display.clone(),
            format!(
                "informational: `{object}` was dropped by schema v{version} and is present \
                 again. `schema_version` reports v{applied}, so the migration ran — the \
                 record is true and its EFFECT has been reverted, which no reader of the \
                 version number can tell. The cause is a binary built before v{version} \
                 opening this catalog: `schema.sql` runs on every open under \
                 `CREATE ... IF NOT EXISTS` and re-creates it, and the migration is \
                 one-shot so nothing drops it again. Not this repo's defect to fix — the \
                 repair is a `DROP` against a machine-local database, and it will be undone \
                 again by the next open from an older binary. Rebuild at HEAD before \
                 trusting this catalog's schema state."
            ),
        ));
    }
    Ok(out)
}

/// MCP entry point. Runs every invariant check and returns a structured
/// report. Reads-only; safe to invoke against a live catalog.
pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let args: Args = serde_json::from_value(args).map_err(|e| {
        LibrarianRecoverableError::with_hint(
            format!("doctor: bad args: {e}"),
            "scope must be one of project|repo|umbrella|all; limit/offset are integers; \
             see librarian(action=\"doctor\") in the input schema",
        )
    })?;

    // Opt-in mutation: export augmentation sidecars. Default (no `fix`) stays read-only.
    if let Some(fix) = args.fix.as_deref() {
        return run_fix(ctx, fix, args.root.as_deref(), args.confirm).await;
    }

    // A report reads the checkout's derived index, so a call with no current project is refused
    // here, before anything is read, as every other read is (E7e-5).
    super::refuse_no_project(ctx)?;

    // Require, not Literal: `doctor` is a search-shaped surface like `find`, so
    // `all` without an umbrella is a request to widen with nothing to widen to.
    // `context` uses Literal because reaching across every project is its point.
    //
    // The comment sits ABOVE the `let` rather than inside the argument list on
    // purpose: `every_resolve_scope_call_names_project_as_its_default` looks for
    // `Scope::Project` within 240 bytes of `resolve_scope(`, and three lines of
    // comment between the two pushes it to 400 — reporting this correct call site
    // as an offender. Measured 2026-09-09; see
    // docs/issues/archive/2026-09-09-a-fixed-byte-window-source-guard-reports-a-correct-call-site.md
    let (effective_scope, scope_fallback) = super::scope::resolve_scope(
        args.scope,
        ctx.current_project.as_deref(),
        super::scope::UmbrellaPolicy::Require,
        super::scope::Scope::Project,
    )?;

    // Managed roots are derived before taking the catalog lock — `managed_roots`
    // only reads `ctx`, and holding the lock across it would widen the critical
    // section for nothing.
    let roots = super::managed_roots(ctx);

    // Config state rather than catalog state: this reads `.codescout/workspace.toml` off
    // disk and touches no connection, so it runs outside the lock alongside
    // `managed_roots` rather than widening the critical section.
    let (declared_root_violations, declared_roots_health) = scan_declared_project_roots(ctx);
    // Filesystem state too, and for the same reason: it reads the active project's
    // `.worktrees/` against `.git/worktrees/`, touches no connection, and so runs outside the
    // lock. See `scan_unregistered_worktree_dirs`.
    let (unregistered_worktree_violations, unregistered_worktree_health) =
        scan_unregistered_worktree_dirs(ctx);
    // The derived checks read the derived index, which is opened (and refreshed, when the checkout
    // has moved) on a blocking thread, so they run here, before the catalog lock below, never under
    // it (E4d-R17): a refresh behind that lock would block every other catalog user. They never
    // refuse the report (E4d-R14): what could not run is named in `summary.not_run`, and the
    // catalog checks below run either way.
    let derived_checks = read_derived_checks(ctx, effective_scope).await?;
    // `DoctorScope::new` takes the connection rather than locking `ctx.catalog` itself, so the
    // report holds the catalog lock once, from here to the `drop` below. In a linked-worktree
    // session `old_ids` (inside `read_derived_checks`) took and released its own short lock before
    // this one; `parking_lot::Mutex` is not reentrant, so no lock may be held across that call.
    let cat = ctx.catalog.lock();
    let mut doctor_scope = scope::DoctorScope::new(effective_scope, ctx, &cat.conn)?;
    // A report only reads, and its ~25 scans read the same files again and again.
    doctor_scope.door().cache_reads();
    // And they extract the same texts again and again; remember each result until the report
    // is built. Keyed by text, so a changed file can never be served a stale answer.
    let _extract_memo = crate::librarian::tools::link_scan::extract::ExtractMemoScope::begin();

    let mut all_violations: Vec<Violation> = Vec::new();

    all_violations.extend(declared_root_violations);
    all_violations.extend(unregistered_worktree_violations);
    // The derived checks' rows, and which checks ran and which did not (E4d-R10, R14).
    let DerivedChecks {
        rows: derived_rows,
        ran,
        not_run,
        docs,
        served,
        stopped,
        unserved,
        remedy: not_opted_in_remedy,
    } = derived_checks;
    // Scans 25-44 read each member checkout from its own derived index (E4d-R16); no member is
    // read from the old catalog.
    doctor_scope.serve(docs);
    // The row scans below skip the rows of a checkout whose rows are no longer kept, for the
    // row-upkeep checks only (E6b-R20).
    doctor_scope.skip_row_upkeep_under(stopped);
    // A checkout that nothing serves from its index (not opted in, pending, failed) contributes
    // no old-catalog row to any check.
    doctor_scope.serve_nothing_under(unserved);
    all_violations.extend(derived_rows);
    // Roots that belong to a workspace this machine knows about but is not
    // managing this session — the discriminator that lets the outside-roots check
    // separate "another workspace's row" from "orphan". Needs the connection, so
    // it runs inside the lock.
    let known_elsewhere = known_workspace_roots(ctx, &cat.conn);
    let (artifact_path_violations, mut outside_scoped_by_project) =
        scan_artifact_paths(&cat.conn, &roots, &known_elsewhere, &mut doctor_scope)?;
    all_violations.extend(artifact_path_violations);
    // `doctor_scope`'s scoped-out rows are folded in LATER, after every scan_* call in
    // this function has had the chance to call `admit()` — see the fold site below,
    // near the end of this function, well after the row-grain checks' own `admit()`
    // call sites. (2026-09-09 review, round 2: an earlier revision folded here,
    // immediately after this one call site, which was an ordering hazard for Tasks
    // 3-5's ~13 further `admit()` call sites among the scans below — any one
    // introduced between this line and the old fold site would have tallied into
    // `scoped_out` but reached no published map.)
    all_violations.extend(scan_commits_git_root(&cat.conn, &mut doctor_scope)?);
    // The CONTENT half of the file/catalog pair, and the direction that had no instrument
    // until 2026-09-07. Its id sibling runs inside `scan_artifact_paths`' row loop above;
    // this one needs the row's `status` column as well, so it takes its own query rather
    // than widening that loop's tuple for every other check sharing it.
    all_violations.extend(scan_frontmatter_status_mismatches(
        &mut doctor_scope,
        &cat.conn,
    )?);
    // One ledger defining a token twice — what a cross-host merge produces. See
    // `scan_entry_defined_twice`.
    all_violations.extend(scan_entry_defined_twice(&mut doctor_scope, &cat.conn)?);
    // Two ledgers owning one prefix — the write paths refuse it, so this is the hand-edit,
    // merge and pre-guard population. See `scan_entry_prefix_declared_twice`.
    all_violations.extend(scan_entry_prefix_declared_twice(
        &mut doctor_scope,
        &cat.conn,
    )?);
    // Starts from the citation graph rather than a known ledger's claimed entries — the
    // gap link_scan's own report does not reach. See
    // `scan_cited_prefix_with_no_definer`. Scoped like the entry-validity family (Ruling
    // 17): the corpus decides whether a prefix is unowned, the active project decides
    // whether this reader is handed it.
    let cited_prefix_violations = scan_cited_prefix_with_no_definer(&mut doctor_scope, &cat.conn)?;
    all_violations.extend(cited_prefix_violations);
    // The one check here that needs no threshold: a citation naming an archive path that
    // holds nothing, for a bug still sitting un-archived, is wrong in every world. See
    // `scan_premature_archive_citation`.
    all_violations.extend(scan_premature_archive_citation(
        &cat.conn,
        &mut doctor_scope,
    )?);
    // Reads bug-file frontmatter rather than catalog columns: `unverified:` lands in
    // `extra`, which is not indexed. The SQL narrows first, so only terminal bug rows
    // are ever opened.
    all_violations.extend(scan_terminal_status_with_caveat(
        &mut doctor_scope,
        &cat.conn,
    )?);
    // The reader half of the one artifact state with no on-disk form. Reads frontmatter
    // off disk for the same reason as the check above — `expects_augmentation` lands in
    // `extra`, which is not catalog-indexed — but narrows via LEFT JOIN first, so only
    // artifacts that could violate are ever opened.
    all_violations.extend(scan_augmentation_declared_but_absent(
        &mut doctor_scope,
        &cat.conn,
    )?);
    // The inverse population of the check above: artifacts that DO have a row, whose
    // committed sidecar may nonetheless disagree with it. Reports only — drift has a
    // direction this cannot determine, and guessing it would overwrite a pulled shape.
    all_violations.extend(scan_sidecar_shape_drift(&cat.conn, &mut doctor_scope)?);
    // Per-entry cross-file citation exposure, computed once and shared by every check
    // in the validity-decay family (Tasks 5-7) so each prices its worklist against the
    // same population rather than recomputing it. Stays GLOBAL/unscoped — Ruling 17 —
    // even though the three checks below now scope their REPORTED population to the
    // active project: narrowing the metric itself would understate real cross-repo
    // exposure and manufacture false negatives.
    let indegree = entry_indegree_of(&doctor_scope, &cat.conn)?;
    let conditional_violations =
        scan_conditional_past_due(&mut doctor_scope, &cat.conn, &indegree)?;
    all_violations.extend(conditional_violations);
    // Same shared `indegree`; today's date is computed once here rather than inside
    // `scan_dated_stale` itself, so the horizon comparison stays deterministic under test.
    let today_epoch_days = {
        let epoch = chrono::NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
        (chrono::Utc::now().date_naive() - epoch).num_days()
    };
    let dated_violations =
        scan_dated_stale(&mut doctor_scope, &cat.conn, &indegree, today_epoch_days)?;
    all_violations.extend(dated_violations);
    // Same shared `indegree`; the inverse question of the two checks above — a
    // load-bearing entry that declares no class at all, rather than one whose
    // declared class needs revisiting.
    let cited_violations = scan_cited_but_undeclared(&mut doctor_scope, &cat.conn, &indegree)?;
    all_violations.extend(cited_violations);
    // The fourth partition of the family: a declaration that FAILED to parse at all
    // (shape-invalid, calendar-invalid, or an unknown class). Unlike the three above,
    // this one takes no `indegree` — it is deliberately ungated on exposure; see
    // `scan_validity_unparseable`'s own doc comment for the reasoning and the measured
    // population size that justifies it today.
    let unparseable_violations = scan_validity_unparseable(&mut doctor_scope, &cat.conn)?;
    all_violations.extend(unparseable_violations);
    // Entry-validity and cited-prefix scoped-out rows are folded from `doctor_scope`
    // at the single fold site later in this function (after every admit()-capable scan
    // has run) — see the comment there for why the fold cannot happen here.
    // Needs both `ctx` (for the repo to resolve against) and the connection, so unlike
    // `scan_declared_project_roots` it runs inside the lock. Its health block is carried
    // out to `catalog_health` below, because a clean result over 54 of 350 archived files
    // must not read as "every archived fix resolves".
    let (fix_sha_violations, archived_fix_shas) =
        scan_archived_fix_sha_unresolvable(ctx, &mut doctor_scope, &cat.conn)?;
    all_violations.extend(fix_sha_violations);
    // The complement of the check above: it validates a declared anchor, this one reports
    // a record that declares none. Scoped to LIVE terminal bug files — 297 of 355 archived
    // files predate the rule, and the guide calls those stale instructions rather than debt.
    all_violations.extend(scan_terminal_status_without_fix_anchor(
        &mut doctor_scope,
        &cat.conn,
    )?);
    // The mirror of the check above, and the direction that had no instrument: a record whose
    // BODY declares a patch-id while its status still says `open`. Detectable only by reading
    // bodies, which is why the two cheap frontmatter-keyed checks exist and this one did not.
    all_violations.extend(scan_non_terminal_status_with_fix_anchor(
        &mut doctor_scope,
        &cat.conn,
    )?);
    // The check above needs the bug FILE to declare something. This one needs it to declare
    // NOTHING, and reads the source tree instead — the case where a fix landed and the record
    // was never touched at all, which is how four live `high` records went stale in one week
    // with every existing check correctly reporting 0. Health block carried out to
    // `catalog_health` below for the same reason as `archived_fix_shas`: a zero here is scoped
    // to settled, single-line, non-markdown citations and must not read as "no bug is stale".
    let (cited_from_source_violations, open_bug_source_citations) =
        scan_open_bug_cited_from_source(ctx, &mut doctor_scope, &cat.conn)?;
    all_violations.extend(cited_from_source_violations);
    // Both checks above answer "is a fix pointer declared?". This one answers why that
    // answer can be confidently wrong: an unterminated fence mutes every line-anchored
    // scan below it, so a "nothing declared" finding may be about the parse and not the
    // file. Ordered here so the two readings sit together in the report.
    all_violations.extend(scan_unterminated_fence(&mut doctor_scope, &cat.conn)?);

    // The reader half of `status: taken`. Without this line the check compiles, its own
    // tests pass, and `librarian(action="doctor")` never calls it — which is exactly the
    // failure mode the status exists to make visible.
    //
    // Called UNCONDITIONALLY, with an empty profile list where `home_dir()` yields
    // nothing. Gating this on `if let Some(home)` reproduced that same failure mode in
    // the registration line itself: with `$HOME` unset the whole check went silent and a
    // repo full of dead claims was indistinguishable from a clean one. `claim_without_
    // claimant` needs no registry at all and was suppressed with the rest. An empty list
    // degrades honestly instead — every claim resolves `UnresolvableHere`, and the detail
    // says no registries were found rather than naming an empty scope.
    all_violations.extend(scan_claim_liveness(
        &mut doctor_scope,
        &cat.conn,
        &crate::platform::home_dir()
            .map(|h| crate::librarian::session_registry::default_profile_dirs(&h))
            .unwrap_or_default(),
        &crate::librarian::session_registry::RealProcProbe,
    )?);

    // Catalog-grain, so it is not folded through `doctor_scope`: the finding names the
    // database this connection is attached to, which belongs to no project. See
    // `every_declared_check_is_scope_gated_or_a_named_exemption`'s EXEMPT block.
    all_violations.extend(scan_retired_objects(&cat.conn)?);

    // Ruling 17 for the row-grain checks that carry no per-row state beyond their own
    // (id, abs_path): each such `scan_*` now calls `doctor_scope.admit(check, id,
    // abs_path)` in its own row loop — the same mechanism the entry-validity family
    // and `scan_cited_prefix_with_no_definer` already use — rather than this function
    // post-filtering the finished `all_violations` list against a hardcoded name list.
    // `SCOPED_ROW_CHECKS` and its `retain()` (both removed here) tested
    // `super::containing_root(&[cp.git_root], ...)`; `DoctorScope::admit` tests
    // `cp.abs_path` for `Scope::Project`. Retiring the retain therefore moves these
    // eleven checks' scoping unit from `git_root` to `abs_path` — a deliberate, real
    // narrowing (a monorepo subdirectory outside the active project's `abs_path` but
    // still under its `git_root` is now scoped out at `Scope::Project`, same as every
    // other row-grain check), not a bug. See
    // `params_behind_body_scopes_by_abs_path_not_by_git_root` below for the
    // discriminating test, and `scope_repo_admits_a_path_under_git_root_that_project_
    // scope_refuses` in `scope.rs` for the scope-layer precedent this mirrors.
    let mut row_checks_scoped_by_project: std::collections::BTreeMap<String, usize> =
        Default::default();
    // Ruling 17, Critical 1 (2026-09-09 review, round 2 — PROMOTED this round to fix
    // an ordering hazard): fold `doctor_scope`'s scoped-out rows into their own
    // check's destination map HERE, after every scan_* call above — including this
    // file's own `scan_artifact_paths` — has had the chance to call `admit()`. The
    // original fix folded `abs_path_outside_managed_roots` immediately after
    // `scan_artifact_paths` returned, which was safe only because nothing else called
    // `admit()` yet; Tasks 3-5 add roughly 13 more call sites among the scans above,
    // and any one introduced between that old fold site and this comment would have
    // tallied into `scoped_out` but reached no published map — the false negative
    // Ruling 17 forbids, reintroduced by ordering rather than by omission. Moving the
    // fold to run LAST, after every admit()-capable scan, removes the hazard instead
    // of documenting around it: there is no longer an earlier fold site to miss.
    //
    // `outside_scope_refused_by_project` is kept as its own map, not merged in place,
    // so the hint text below can name "claimed elsewhere" (`known_elsewhere`, already
    // folded into `outside_scoped_by_project` by `scan_artifact_paths`'s own return
    // value) and "outside the active scope" (`doctor_scope`'s refusals, this map) as
    // the two different reasons they are — see the `hint_parts` block below.
    let outside_scope_refused_by_project: std::collections::BTreeMap<String, usize> = doctor_scope
        .scoped_out()
        .get("abs_path_outside_managed_roots")
        .cloned()
        .unwrap_or_default();
    let outside_known_elsewhere_by_project = outside_scoped_by_project.clone();
    for (group, n) in &outside_scope_refused_by_project {
        *outside_scoped_by_project.entry(group.clone()).or_insert(0) += n;
    }
    // The row-grain checks converted onto `DoctorScope::admit` (Task 4) fold their own
    // scoped-out sub-maps into `row_checks_scoped_by_project` HERE, in this same fold site —
    // after every scan_* call above has had the chance to call `admit()`, same ordering
    // reasoning as `outside_scope_refused_by_project` above. `ROW_GRAIN_SCOPED_CHECKS` is the
    // shared source of truth for this loop and for the hint legend below (2026-09-09 review,
    // Important 2) — a check that calls `admit()` into this map but is missing from that array
    // silently vanishes from both.
    for check in ROW_GRAIN_SCOPED_CHECKS.iter().map(|c| c.as_str()) {
        if let Some(sub) = doctor_scope.scoped_out().get(check) {
            for (group, n) in sub {
                *row_checks_scoped_by_project
                    .entry(group.clone())
                    .or_insert(0) += n;
            }
        }
    }

    // Entry-validity rows scoped OUT of the report because they belong to a project
    // root other than the active one (Fix 2 for MF-1; Task 3 moved this from an
    // inline accumulation right after the four scans to this shared fold site, same
    // reasoning as `outside_scope_refused_by_project` above). A scoped-out row never
    // becomes a `Violation`, so `summary.total` cannot count it the way the
    // `abs_path_outside_managed_roots` sampler's elided rows are counted — this map is
    // how the drop stays visible instead of silent. Combined across all four checks
    // rather than kept per-check: the reader-facing question is "how much of my
    // worklist is actually mine", not which check it came from.
    let mut entry_validity_scoped_by_project: std::collections::BTreeMap<String, usize> =
        Default::default();
    for check in [
        Check::EntryConditionalPastDue.as_str(),
        Check::EntryDatedStale.as_str(),
        Check::EntryCitedFromOutsideButUndeclared.as_str(),
        Check::ValidityUnparseable.as_str(),
    ] {
        if let Some(sub) = doctor_scope.scoped_out().get(check) {
            for (group, n) in sub {
                *entry_validity_scoped_by_project
                    .entry(group.clone())
                    .or_insert(0) += n;
            }
        }
    }
    // Same shape as above, for the fifth and last `admit()`-consuming check —
    // `scan_cited_prefix_with_no_definer`'s own map has only one check to fold, so a
    // plain `.cloned()` off `doctor_scope` stands in for the loop above.
    let cited_prefix_scoped: std::collections::BTreeMap<String, usize> = doctor_scope
        .scoped_out()
        .get(Check::CitedPrefixWithNoDefiner.as_str())
        .cloned()
        .unwrap_or_default();

    // Catalog health: hidden-row count from the GC lifecycle (Tasks 1-5).
    // Reads happen while the lock is still held — kept minimal, then dropped
    // before computing the summary below.
    let now_ms = chrono::Utc::now().timestamp_millis();
    let cutoff = crate::librarian::catalog::gc::visibility_cutoff_ms(&cat.conn, now_ms)?;
    let hidden_rows = crate::librarian::catalog::gc::hidden_count(&cat.conn, cutoff)?;
    let (slugs_with, slugs_without) =
        crate::librarian::catalog::artifact::slug_coverage(&cat.conn)?;

    // Move-candidate detection (Task 9): needs the ACTIVE repo's git root.
    // The librarian ToolContext exposes it as `current_project.git_root`,
    // populated per-call by `LibrarianAdapter::derive_ctx` from the host's
    // currently-active project (see current_project.rs). No active project
    // (e.g. a config-only caller, or an unresolvable path) means no
    // candidates — same as Task 6's placeholder. Done while the lock is
    // still held, since `detect_move_candidates` needs `&cat.conn`.
    let candidates = match ctx.current_project.as_deref() {
        Some(cp) => {
            let active_git_root = crate::util::fs::RepoPath::from_path(&cp.git_root).into_string();
            crate::librarian::catalog::gc::detect_move_candidates(&cat.conn, &active_git_root)?
        }
        None => Vec::new(),
    };

    // Computed here, not beside the other catalog_health inserts below: the
    // lock is dropped immediately after (next line) to keep lock scope
    // minimal, and audit::health needs &cat.conn.
    let mut audit_health = crate::librarian::catalog::audit::health(&cat.conn)?;
    // Task 6: scoped to the active project's repo root (main checkout for a
    // linked worktree) — same destination `export` itself now uses. No
    // active project means no scope to report against, same degradation as
    // the move-candidate detection just above.
    let pending = match ctx.current_project.as_deref() {
        Some(cp) => {
            let audit_repo_root = cp.main_root.as_deref().unwrap_or(&cp.git_root);
            crate::librarian::catalog::audit::shard::unexported_count(&cat.conn, audit_repo_root)?
        }
        None => 0,
    };
    audit_health["host"] = json!(crate::librarian::catalog::audit::host::resolve_host_id(
        &cat.conn
    )?);
    // Present only after a re-mint, so its ABSENCE is the ordinary state and carries no
    // claim — a catalog transported before that check shipped is indistinguishable from a
    // native one.
    //
    // **It reports the STRANDED ROWS, not merely the identity match, and that distinction is
    // the whole reason this block is more than one line.** Once `resolve_host_id` re-mints,
    // the identity is correct AND the export is complete by the watermark's own accounting —
    // the watermark is per-repo and never rolls back, so every row already emitted under the
    // foreign id stays counted as exported. A field that said only "the stored id matches
    // this host" would therefore read clean while thousands of rows sit in another machine's
    // shard with nothing owed by any counter. That is the fix hiding the symptom and leaving
    // the loss, which is worse than the bug: the bug at least left a wrong-looking filename
    // in `git status`. Raised by sessionId cda3afe5-17b8-4863-9f4c-9fe4eadbc17b, who wrote
    // the original report.
    if let Some(prev) = crate::librarian::catalog::audit::host::previous_host_id(&cat.conn)? {
        audit_health["host_previous"] = json!(prev);
        let mut stranded_files: Vec<Value> = Vec::new();
        let mut stranded_rows = 0usize;
        if let Some(cp) = ctx.current_project.as_deref() {
            let audit_repo_root = cp.main_root.as_deref().unwrap_or(&cp.git_root);
            let dir = crate::librarian::catalog::audit::host::audit_dir(audit_repo_root);
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    let Some((shard_host, _month)) =
                        crate::librarian::catalog::audit::host::parse_shard_file_name(&name)
                    else {
                        continue;
                    };
                    if shard_host != prev {
                        continue;
                    }
                    // Line count, not a parse: a stranded-row COUNT is what an operator
                    // acts on, and a malformed line is still a stranded line. Through the read
                    // door: the shard directory is committed, so a repository can ship a link
                    // there, and a count of a file outside it is not this repository's.
                    let rows = crate::librarian::read_door::ReadDoor::new(vec![
                        audit_repo_root.to_path_buf()
                    ])
                    .text(&entry.path())
                    .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
                    .unwrap_or(0);
                    stranded_rows += rows;
                    stranded_files.push(json!({ "file": name, "rows": rows }));
                }
            }
        }
        audit_health["host_previous_stranded_rows"] = json!(stranded_rows);
        audit_health["host_previous_shards"] = json!(stranded_files);
        audit_health["host_previous_hint"] = json!(format!(
            "this catalog previously carried `{prev}`, minted on another machine. \
             {stranded_rows} row(s) sit in that host's shard(s) under its identity, and \
             `unexported_rows` will NOT count them — the per-repo export watermark already \
             passed them and does not roll back, so by every other number here the export is \
             complete. Re-emitting them under this host's id requires deliberately rolling \
             that watermark back; nothing does it automatically. Session attribution survives \
             regardless: audit rows carry `actor`, which is a sessionId, so WHO wrote a row \
             is recoverable even where WHICH MACHINE is not."
        ));
    }
    audit_health["unexported_rows"] = json!(pending);
    if pending > 0 {
        // Reworded, not filtered (cheap fix, task-6 round-3 review):
        // `pending` still includes commits/churn rows, which can never
        // appear in a shard line (export always skips them) and are the
        // large majority of a fresh trail's count — "not in a committed
        // shard" read as a claim about every one of those rows, when most
        // will never be shard material at all. "still to process" makes no
        // claim about which rows would actually produce a line.
        audit_health["hint"] = json!(format!(
            "{pending} audit rows are still to process for export (most rows are skip-only bookkeeping — commits already live in git, reindex churn is never audited — so this is not a count of rows a shard is missing) — run librarian(action=\"audit_log\", export=true) and commit .codescout/audit/. A shard is a replica: it is only as fresh as its last export."
        ));
    }

    // Drop the lock before computing the summary — keeps lock scope minimal.
    drop(cat);

    // BOTH summary numbers are taken here, above the truncation below, so they
    // describe the same set and `total == by_check.values().sum()` holds by
    // construction — asserted by `summary_total_partitions_by_check`.
    //
    // Reading `all_violations.len()` *after* the `retain` is what broke that:
    // `total` counted the 10 shown rows while `by_check` counted all of them,
    // in the same `summary` object, with neither labelled as authoritative.
    // It is the same defect the audit-doc-refs counters shipped in
    // `docs/issues/archive/2026-08-06-audit-doc-refs-gate-is-nondeterministic.md`.
    // Seeded with every declared check at 0 BEFORE counting, so a check that
    // ran and found nothing reports `0` instead of being absent. Absence was
    // the only signal left for "this check did not run", and it collided with
    // the happy case in the one direction that reads as a clean bill of
    // health: a clean catalog produced `by_check: {}`, indistinguishable from
    // a doctor with no checks at all.
    //
    // `total == by_check.values().sum()` still holds — zeros add nothing —
    // which `summary_total_partitions_by_check` asserts.
    // E4d-R10, R14: a derived check is a key only when it ran; one that tried and could not is in
    // `summary.not_run` instead.
    // E6b-R20: a row-upkeep check likewise is a key when it ran on at least one checkout.
    let mut by_check: std::collections::BTreeMap<String, usize> = Check::ALL
        .iter()
        .filter(|c| !(c.is_derived_path_only() || c.is_row_upkeep()) || ran.contains(c))
        .map(|c| (c.as_str().to_string(), 0usize))
        .collect();
    for v in &all_violations {
        *by_check.entry(v.check.clone()).or_insert(0) += 1;
    }
    let total_violations = all_violations.len();

    // The defect/informational split, published as two more numbers rather than as a
    // redefinition of `total`. `total` still means "rows emitted" and still partitions
    // `by_check`; `defects` is the number a gate should act on.
    //
    // Why both: `claim_held_by_live_session` fires on the claim feature's SUCCESS state,
    // so before this split `codescout doctor --fail-on-violations` exited 1 on a healthy
    // repo, and `summary.total` — the number readers quote as "catalog drift" — counted
    // rows the check's own first word calls non-defects. Silently narrowing `total` would
    // have traded one wrong number for another: a reader asking "how many rows will I
    // see?" needs the old meaning, and a reader asking "is anything wrong?" needs the new
    // one. Neither is derivable from the other without this pair, so both ship.
    let informational_violations = total_violations - defect_count(&all_violations);
    let defect_violations = total_violations - informational_violations;

    // Cap the emitted `abs_path_outside_managed_roots` rows. On a catalog
    // spanning several projects this check legitimately fires for every row
    // belonging to another workspace (417 of 1314 on the authoring machine),
    // and an unbounded list buries every other finding in the report.
    //
    // `by_check` and `total` are both computed ABOVE this truncation, so the
    // summary keeps the true count, and the elision is announced in the hint
    // rather than applied silently — a report that quietly drops findings is
    // the same failure mode this check was added to close. `shown` carries the
    // post-truncation length so the two can never be confused for each other.
    // The window is caller-controlled, because a sample nobody can look past is
    // a report that names findings it cannot produce. `limit` widens or narrows
    // it; `offset` pages through the rest. Both rely on the `ORDER BY abs_path`
    // in `scan_artifact_paths` for stability — without it `offset` would page
    // through a set that reshuffles between calls.
    const OUTSIDE_ROOTS_SAMPLE_DEFAULT: usize = 10;
    let sample_limit = args.limit.unwrap_or(OUTSIDE_ROOTS_SAMPLE_DEFAULT);
    let sample_offset = args.offset.unwrap_or(0);

    // Grouped BEFORE the truncation, so every row is accounted for even when
    // most are dropped. This is what keeps an alphabetically-ordered window
    // honest: the first `limit` rows all belong to whichever project sorts
    // first, and the aggregate is how a reader still sees the whole shape and
    // knows which project to page into.
    let mut outside_by_project: std::collections::BTreeMap<String, usize> = Default::default();
    for v in all_violations
        .iter()
        .filter(|v| v.check == "abs_path_outside_managed_roots")
    {
        *outside_by_project
            .entry(outside_roots_group(&v.path))
            .or_insert(0) += 1;
    }
    // Ruling 17: fold the SCOPED-OUT rows back into the metric. They never became
    // `Violation`s, so the loop above cannot see them — and a metric that shrank
    // when the worklist did would understate real cross-repo exposure, which is
    // precisely the false negative this aggregate exists to prevent.
    for (group, n) in &outside_scoped_by_project {
        *outside_by_project.entry(group.clone()).or_insert(0) += n;
    }

    let mut seen_outside = 0usize;
    let mut shown_outside = 0usize;
    let mut elided_outside = 0usize;
    all_violations.retain(|v| {
        if v.check != "abs_path_outside_managed_roots" {
            return true;
        }
        let idx = seen_outside;
        seen_outside += 1;
        if idx >= sample_offset && shown_outside < sample_limit {
            shown_outside += 1;
            true
        } else {
            elided_outside += 1;
            false
        }
    });

    // What the exposure floor withheld from the three floor-gated worklists, by check, split
    // by whether the active scope would have shown the candidate. Every check is listed,
    // zeros included: a `0` has to read as "the floor withheld nothing", which an absent key
    // cannot distinguish from "never measured". `in_scope` is the figure a reader acts on —
    // it is the candidates that would have been rows in THIS report's worklists had they been
    // cited more — and `out_of_scope` is every other root's, so a reader standing in one
    // repo is not shown other repos' candidates as their own.
    let floor_checks = [
        Check::EntryConditionalPastDue.as_str(),
        Check::EntryDatedStale.as_str(),
        Check::EntryCitedFromOutsideButUndeclared.as_str(),
    ];
    let below_floor_by_check = |tally: &std::collections::BTreeMap<String, usize>| {
        floor_checks
            .iter()
            .map(|c| (*c, tally.get(*c).copied().unwrap_or(0)))
            .collect::<std::collections::BTreeMap<&str, usize>>()
    };
    let below_floor_in_scope = below_floor_by_check(doctor_scope.below_floor_in_scope());
    let below_floor_out_of_scope = below_floor_by_check(doctor_scope.below_floor_out_of_scope());
    let mut hint_parts: Vec<String> = Vec::new();
    if elided_outside > 0 {
        let total_outside = shown_outside + elided_outside;
        let next_offset = sample_offset + shown_outside;
        // Naming a parameter WITH a real value is the
        // docs/PROGRESSIVE_DISCOVERABILITY.md § Pattern 1 contract. The previous
        // wording told the reader to inspect the elided rows and named nothing
        // that could reach them, because nothing could.
        hint_parts.push(format!(
            "abs_path_outside_managed_roots fired {total_outside} time(s); showing {shown_outside} from offset {sample_offset}, {elided_outside} elided. \
             Rows are ordered by abs_path, so the window is stable across calls: \
             librarian(action=\"doctor\", limit={total_outside}) returns all of them, \
             or limit={sample_limit}, offset={next_offset} for the next page. \
             catalog_health.outside_roots_total counts every row, elided AND scoped-out ones included \
             (outside_roots_by_project itself may show only the top roots by count below scope=all). \
             A row here is under NO managed root, NO umbrella sibling, and NO repo the catalog has commits for — \
             so nothing on this machine claims it and doc(move)/doc(delete) have nothing to resolve it against."
        ));
    }
    if !outside_known_elsewhere_by_project.is_empty() {
        let total: usize = outside_known_elsewhere_by_project.values().sum();
        let n_projects = outside_known_elsewhere_by_project.len();
        hint_parts.push(format!(
            "{total} outside-managed-roots row(s) across {n_projects} project root(s) were scoped OUT of this \
             report because they belong to a workspace this machine knows about — an umbrella sibling of the \
             active project, or a repo the catalog holds commits for. See \
             catalog_health.outside_roots_scoped_by_project. The metric is unscoped: \
             catalog_health.outside_roots_total still counts them, so cross-repo exposure is not understated."
        ));
    }
    if !outside_scope_refused_by_project.is_empty() {
        let total: usize = outside_scope_refused_by_project.values().sum();
        let n_projects = outside_scope_refused_by_project.len();
        // 2026-09-09 review, Important (round 2): a prior single hint described every
        // row in `outside_scoped_by_project` as "belongs to a workspace this machine
        // knows about", which is false for these — they reach `DoctorScope::admit`
        // ONLY when `known_elsewhere` did NOT already claim them (`scan_artifact_paths`'s
        // `else if`), so by construction nothing on this machine claims them either.
        // They are scoped out for a different reason: they fall outside the ACTIVE
        // SCOPE's own roots (reachable only from a worktree session, for a row that
        // belongs to the main checkout). The old hint's closing clause — "only the
        // worklist is limited to rows nothing on this machine claims" — inverted this:
        // an unclaimed row was DROPPED from the worklist here, not kept in it.
        hint_parts.push(format!(
            "{total} further outside-managed-roots row(s) across {n_projects} project root(s) were scoped OUT \
             of this report for a DIFFERENT reason: nothing on this machine claims them — not an umbrella \
             sibling, not a repo the catalog holds commits for — but they fall outside the active scope's own \
             roots. See catalog_health.outside_roots_scoped_by_project, the SAME published map (both reasons \
             are folded into one map there). The metric is unscoped: catalog_health.outside_roots_total still \
             counts them, so cross-repo exposure is not understated — only the worklist is limited to the \
             active scope."
        ));
    }
    if !entry_validity_scoped_by_project.is_empty() {
        let total_scoped: usize = entry_validity_scoped_by_project.values().sum();
        let n_projects = entry_validity_scoped_by_project.len();
        hint_parts.push(format!(
            "{total_scoped} entry-validity row(s) (entry_conditional_past_due / entry_dated_stale / \
             entry_cited_from_outside_but_undeclared / validity_unparseable) scoped out of this report because they belong \
             to {n_projects} other project root(s) — see catalog_health.entry_validity_scoped_by_project. \
             Exposure itself stays cross-repo (entry_indegree is not scoped); only the reported \
             worklist is limited to the active project, so a developer here is not handed other \
             repos' work."
        ));
    }
    // An empty worklist is the one reading of the exposure floor a reader cannot recover
    // from the lists themselves: "no rows" is true of the entries at or above the floor and
    // false of the check's whole class. So the hint names exactly the checks that returned
    // NO rows while the floor withheld IN-SCOPE candidates, and stays silent otherwise — a
    // check with rows is already being read as a worklist, the count is in
    // `summary.below_exposure_floor`, and a sentence on every call (undeclared entries
    // below the floor always exist) would be noise attached to every result.
    let empty_but_withheld: Vec<String> = floor_checks
        .iter()
        .filter_map(|c| {
            let reported = by_check.get(*c).copied().unwrap_or(0);
            let withheld = below_floor_in_scope.get(*c).copied().unwrap_or(0);
            (reported == 0 && withheld > 0).then(|| format!("{c} ({withheld})"))
        })
        .collect();
    if !empty_but_withheld.is_empty() {
        hint_parts.push(format!(
            "{} returned no rows in this scope, but the exposure floor withheld in-scope \
             candidate(s) — count in parentheses — because each is cited fewer than \
             {EXPOSURE_THRESHOLD} times. An empty list here is the list of entries at or \
             above that floor, not of every such entry in the project; \
             summary.below_exposure_floor.in_scope has the per-check counts.",
            empty_but_withheld.join(" / ")
        ));
    }
    if !cited_prefix_scoped.is_empty() {
        let total_scoped: usize = cited_prefix_scoped.values().sum();
        let n_projects = cited_prefix_scoped.len();
        hint_parts.push(format!(
            "{total_scoped} cited_prefix_with_no_definer finding(s) across {n_projects} other project \
             root(s) were scoped OUT of this report — the prefix is genuinely unowned, but its citations \
             are not in the active project. See catalog_health.cited_prefix_scoped_by_project. \
             Definers stay corpus-wide: narrowing them would make every prefix defined only in a sibling \
             repo fire here as unowned, so the metric is not scoped — only the worklist is."
        ));
    }
    if !row_checks_scoped_by_project.is_empty() {
        let total_scoped: usize = row_checks_scoped_by_project.values().sum();
        let n_projects = row_checks_scoped_by_project.len();
        let check_list = ROW_GRAIN_SCOPED_CHECKS
            .iter()
            .map(|c| c.as_str())
            .collect::<Vec<_>>()
            .join(" / ");
        hint_parts.push(format!(
            "{total_scoped} row-grain finding(s) ({check_list}) across \
             {n_projects} other \
             project root(s) were scoped OUT of this report — see \
             catalog_health.row_checks_scoped_by_project."
        ));
    }
    // Task 7 (relevance exemption's denominator): fires only at 0, because a nonzero
    // count needs no explanation — the exemption is doing its job. At 0 (today's
    // catalog), the exemption is inert, and R3 established that link_scan *can* create
    // a cross-root edge — but only for a bare artifact id or an unqualified entry token
    // resolving uniquely inside a declared [[umbrella]]; a repo-qualified `<repo>:TOKEN`
    // citation is designed to never become one ("edges do not span workspaces"). Naming a hint
    // that cannot actually help is the defect this repo has already measured once; this hint
    // names the form
    // that works. The count reads the derived `cross_repo` edges (`DocSource::cross_root_cites`),
    // not the catalog tables. It is `None` only at `Scope::All`, which a call reaches with no
    // current project alone, and that call is refused.
    if doctor_scope.cross_root_cites_edges() == Some(0) {
        hint_parts.push(
            "0 cross_root_cites_edges: no derived cross_repo edge crosses this scope's root \
             boundary, so DoctorScope::admit's relevance exemption has nothing to admit right \
             now — inert, not broken. To create one, cite a document of a checkout outside \
             this scope (at `scope=project`, an umbrella sibling) from one inside it as \
             [[repo/key]], using that \
             repository's committed name (.codescout/repo.toml) and a key exactly one of its \
             documents holds; the derived index reads the citation from the file."
                .to_string(),
        );
    }
    if let Some(n) = declared_roots_health
        .get("missing")
        .and_then(Value::as_u64)
        .filter(|n| *n > 0)
    {
        hint_parts.push(format!(
            "declared_root_missing fired {n} time(s): .codescout/workspace.toml declares \
             sub-project root(s) that are not directories. That file is gitignored and \
             per-machine, so no diff or review will surface it — repair it there. \
             Cross-repo grouping belongs in an [[umbrella]], not a [[project]]."
        ));
    }
    if let Some(n) = unregistered_worktree_health
        .get("unregistered")
        .and_then(Value::as_u64)
        .filter(|n| *n > 0)
    {
        hint_parts.push(format!(
            "unregistered_worktree_dir fired {n} time(s): .worktrees/ holds director(ies) git \
             does not know as worktrees. `git worktree list` and `git status` are both blind to \
             them (the latter because .worktrees/ is gitignored), so this is the only place they \
             surface. Each finding names the session recorded in its own residue; check it is \
             not still running, then remove the directory or re-register it."
        ));
    }
    let health_hint = hint_parts.join(" ");

    let mut catalog_health = serde_json::Map::new();
    catalog_health.insert("hidden_rows".to_string(), json!(hidden_rows));
    // Slug backfill progress. Reported unconditionally so the gap is visible before
    // anyone needs it: `entry_cite.src_slug` FKs `artifact(slug)`, so every row without
    // one is a source that cannot carry an entry-grain citation.
    catalog_health.insert(
        "slug_coverage".to_string(),
        json!({ "with_slug": slugs_with, "without_slug": slugs_without }),
    );
    catalog_health.insert("move_candidates".to_string(), json!(candidates.len()));
    if !candidates.is_empty() {
        let detail: Vec<Value> = candidates
            .iter()
            .map(|c| {
                json!({
                    "old_root": c.old_root,
                    "new_root": c.new_root,
                    "shared_commits": c.shared_commits,
                    "artifact_rows": c.artifact_rows,
                })
            })
            .collect();
        catalog_health.insert("move_candidates_detail".to_string(), json!(detail));
    }
    // Ruling 17 requires the METRIC to stay global at every scope; it does not
    // require the DISPLAY to. `outside_roots_total` is that metric: emitted
    // unconditionally, including at `Scope::All` and including when the map below
    // is empty, so a reader never has to sum a (possibly truncated) map to learn
    // the real exposure.
    let outside_roots_total: usize = outside_by_project.values().sum();
    catalog_health.insert(
        "outside_roots_total".to_string(),
        json!(outside_roots_total),
    );
    if !outside_by_project.is_empty() {
        // `outside_roots_by_project` collapses to the top
        // `OUTSIDE_ROOTS_DISPLAY_LIMIT` roots by row count — on the live catalog this
        // map held 112 entries, ~114 lines of a 316-line health block. The tail is
        // reported in SIBLING fields (outside_roots_shown/_elided, outside_rows_elided),
        // never as pseudo-keys inside the map itself: every other value here is
        // rows-under-one-root, and a `_other_roots`/`_other_rows` pair would break
        // `sum(values())` for `outside_roots_by_project_counts_elided_rows_too` (below)
        // and hand a key-iterating caller two fake roots. When the map is not collapsed both
        // elided fields report 0 — Ruling 17 governs the metric, not the point at which the
        // display is allowed to widen.
        // cap-class: RESULT_CAP doctor.outside_roots_display — probed
        const OUTSIDE_ROOTS_DISPLAY_LIMIT: usize = 10;
        let total_roots = outside_by_project.len();
        // A call with no current project is refused, so `Scope::All` is never reached:
        // `resolve_scope` under `UmbrellaPolicy::Require` aliases an explicit `all` to
        // `Scope::Umbrella` when the active project has an umbrella, and ERRORS when it does
        // not. That is deliberate — it IS the user's ceiling (at most umbrella siblings, never
        // the whole machine) — so do not "fix" it by loosening the policy. A caller who wants
        // the full inventory regardless of scope already has a route: the response's own
        // `limit`/`offset` paging, or reading `outside_roots_total`, which stays exact and
        // unconditional at every scope.
        let collapse = total_roots > OUTSIDE_ROOTS_DISPLAY_LIMIT;
        if collapse {
            let mut by_count: Vec<(String, usize)> = outside_by_project.into_iter().collect();
            // Highest row count first; tie-break lexically so the displayed set is
            // deterministic rather than riding on BTreeMap's incidental key order.
            by_count.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let displayed: std::collections::BTreeMap<String, usize> = by_count
                .into_iter()
                .take(OUTSIDE_ROOTS_DISPLAY_LIMIT)
                .collect();
            let shown_rows: usize = displayed.values().sum();
            catalog_health.insert("outside_roots_shown".to_string(), json!(displayed.len()));
            catalog_health.insert(
                "outside_roots_elided".to_string(),
                json!(total_roots - displayed.len()),
            );
            catalog_health.insert(
                "outside_rows_elided".to_string(),
                json!(outside_roots_total - shown_rows),
            );
            catalog_health.insert("outside_roots_by_project".to_string(), json!(displayed));
        } else {
            catalog_health.insert("outside_roots_shown".to_string(), json!(total_roots));
            catalog_health.insert("outside_roots_elided".to_string(), json!(0usize));
            catalog_health.insert("outside_rows_elided".to_string(), json!(0usize));
            catalog_health.insert(
                "outside_roots_by_project".to_string(),
                json!(outside_by_project),
            );
        }
    }
    if !outside_scoped_by_project.is_empty() {
        catalog_health.insert(
            "outside_roots_scoped_by_project".to_string(),
            json!(outside_scoped_by_project),
        );
    }
    if !entry_validity_scoped_by_project.is_empty() {
        catalog_health.insert(
            "entry_validity_scoped_by_project".to_string(),
            json!(entry_validity_scoped_by_project),
        );
    }
    if !cited_prefix_scoped.is_empty() {
        catalog_health.insert(
            "cited_prefix_scoped_by_project".to_string(),
            json!(cited_prefix_scoped),
        );
    }
    if !row_checks_scoped_by_project.is_empty() {
        catalog_health.insert(
            "row_checks_scoped_by_project".to_string(),
            json!(row_checks_scoped_by_project),
        );
    }
    // Task 7: published unconditionally, including 0 — the zero-case hint above is
    // what keeps 0 legible as "inert" rather than "broken". 2026-09-09 review round 1,
    // Important 1: `Option<usize>` serializes `None` (Scope::All — the query never
    // ran) as JSON `null`, distinct from `Some(0)` (a real measured zero) — do not
    // read `null` here as "zero crossings."
    catalog_health.insert(
        "cross_root_cites_edges".to_string(),
        json!(doctor_scope.cross_root_cites_edges()),
    );
    // Always present, even when nothing fired: its `note` is how a SKIP (linked worktree,
    // absent/unreadable/unparseable config) stays distinguishable from a pass.
    catalog_health.insert("declared_roots".to_string(), declared_roots_health);
    // Always present, for the same reason: its `note` is how "no .worktrees/" or an unreadable
    // one stays distinguishable from a directory that was examined and found clean.
    catalog_health.insert(
        "unregistered_worktree_dirs".to_string(),
        unregistered_worktree_health,
    );
    catalog_health.insert("archived_fix_shas".to_string(), archived_fix_shas);
    catalog_health.insert(
        "open_bug_source_citations".to_string(),
        open_bug_source_citations,
    );
    catalog_health.insert("audit".to_string(), audit_health);
    catalog_health.insert("hint".to_string(), json!(health_hint));

    let mut report = json!({
        "violations": all_violations,
        "summary": {
            "total": total_violations,
            "defects": defect_violations,
            "informational": informational_violations,
            "shown": all_violations.len(),
            "by_check": by_check,
            // How many candidates the exposure floor withheld from the three worklists
            // above, so those lists cannot read as the complete population. Always
            // present, zeros included. Split by scope: `in_scope` counts the candidates
            // this report's worklists would have shown had they been cited at least
            // `floor` times (the figure to act on); `out_of_scope` counts the ones under
            // other project roots, which `by_check` never showed in any case.
            "below_exposure_floor": {
                "floor": EXPOSURE_THRESHOLD,
                "in_scope": below_floor_in_scope,
                "out_of_scope": below_floor_out_of_scope,
                "scope": "per check: every non-archived entry that belongs to the check's \
                          class (declared conditional; dated past the horizon; undeclared), \
                          counted once per file and id, and is cited fewer than `floor` \
                          times. `in_scope` is those the active scope would admit; \
                          `out_of_scope` those under other roots. Together they are \
                          catalog-wide. The listed rows are the in-scope entries at or \
                          above `floor`",
            },
        },
        "catalog_health": catalog_health,
        "scope": super::scope::ScopeApplied {
            scope: effective_scope,
            abs_path: ctx.current_project.as_deref().map(|c| c.abs_path.clone()),
            git_root: ctx.current_project.as_deref().map(|c| c.git_root.clone()),
            umbrella: ctx.current_project.as_deref().and_then(|c| c.umbrella.clone()),
        }
        .to_json(),
        "scope_fallback": scope_fallback,
    });
    // `[]` when every derived check ran (E4d-R14).
    report["summary"]["not_run"] = json!(not_run);
    // Beside it: the store each member checkout was served from (E4d-R16), so a count can be read
    // for the checkouts it covers.
    report["summary"]["served"] = json!(served);
    // One line, only when a checkout of the report has not opted in (E7e-1): which, and what to
    // commit. The row-upkeep checks do not run on it, so its old rows are in no row of the report.
    if let Some(remedy) = not_opted_in_remedy {
        report["summary"]["not_opted_in_remedy"] = json!(remedy);
    }
    Ok(report)
}

/// Write a committed sidecar for every augmented artifact under `scope_root` that has none,
/// and stamp the artifact's `expects_augmentation:` to name it.
///
/// This is the export half of making shape travel, and it is the one that is
/// **time-sensitive on a machine that still holds rows others have lost**: the catalog is
/// gitignored, machine-local, and has no backup, so an augmentation absent from every clone
/// exists in exactly one place until this runs.
///
/// Skips an artifact whose sidecar already exists AND is already declared — so it is
/// idempotent, and a second run reports 0 exported rather than rewriting files.
///
/// **The skip is REPORTED, not merely `continue`d.** Idempotence is correct; delivering it
/// through silence was not. A decision to decline leaves no trace in a count of what was
/// written, so `exported: 0` is a truthful answer to "how many did you create?" and the
/// wrong answer to "did you fix my drift?" — which is what callers sent here actually
/// asked. `sidecar_shape_drift` prescribed this fix for a case whose sidecar exists by that
/// check's own precondition, making every such run a guaranteed no-op that returned no
/// error and named no artifact. The remedy text is fixed; this reports the no-op whether or
/// not anyone suspected one.
fn export_augmentation_sidecars(
    cat: &crate::librarian::catalog::Catalog,
    scope_root: &std::path::Path,
    confirm: bool,
) -> Result<(Vec<Value>, Vec<Value>, Vec<Value>)> {
    use crate::librarian::augmentation_sidecar as sidecar;

    let mut stmt = cat.conn.prepare(
        "SELECT a.id, a.abs_path FROM artifact a \
         JOIN artifact_augmentation g ON g.artifact_id = a.id \
         WHERE a.missing_since IS NULL \
         ORDER BY a.abs_path",
    )?;
    let rows: Vec<(String, String)> = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<_>>()?;

    let mut exported: Vec<Value> = Vec::new();
    let mut failed: Vec<Value> = Vec::new();
    let mut skipped: Vec<Value> = Vec::new();
    // The document that holds each sidecar path in this run. `rel_path_for` joins the components
    // of a path with `-`, so `docs/a-b.md` and `docs/a/b.md` name one sidecar; the first document
    // by path owns it and a later one is refused, because both writes would land in one file.
    let mut claimed: std::collections::HashMap<String, String> = std::collections::HashMap::new();

    for (id, abs_path) in rows {
        let art = std::path::Path::new(&abs_path);
        // Component-boundary containment, the same predicate the other writing fixes use:
        // a prefix match would let `/repo-backup` pass as `/repo`, and this WRITES.
        // Out of scope is not a decision about this artifact, so it stays unreported.
        if !art.starts_with(scope_root) {
            continue;
        }
        let sidecar_abs = sidecar::path_for(scope_root, art);
        let sidecar_rel = sidecar::rel_path_for(scope_root, art);

        // Through the read door with the write door's leaf rule first: this export STAMPS the
        // artifact, so a file the stamp would refuse is not read either. The refusal is reported
        // with its reason.
        let content =
            match crate::librarian::read_door::ReadDoor::new(vec![scope_root.to_path_buf()])
                .text_for_write(art)
            {
                Ok(c) => c,
                Err(e) if e.is_refusal() => {
                    failed.push(json!({ "path": abs_path, "error": e.to_string() }));
                    continue;
                }
                Err(_) => {
                    failed.push(json!({ "path": abs_path, "error": "unreadable" }));
                    continue;
                }
            };
        let declared_already = crate::librarian::frontmatter::parse(&content)
            .ok()
            .and_then(|(fm, _)| fm)
            .and_then(|fm| fm.extra.get("expects_augmentation").cloned())
            .is_some_and(|v| {
                matches!(parse_declaration(&v), Declaration::Declared { sidecar: Some(s) } if s == sidecar_rel)
            });
        let owner = claimed
            .entry(sidecar_rel.clone())
            .or_insert_with(|| abs_path.clone())
            .clone();
        if declared_already && sidecar_abs.is_file() {
            skipped.push(json!({
                "path": abs_path,
                "sidecar": sidecar_rel,
                "reason": "already exported and declared — this fix CREATES sidecars and \
                           never refreshes them. To republish a shape this catalog owns, \
                           delete the sidecar and re-run.",
            }));
            continue;
        }
        if owner != abs_path {
            failed.push(json!({
                "path": abs_path,
                "error": format!(
                    "its sidecar path {sidecar_rel} is already the sidecar path of {owner}: \
                         the name joins the components of a path with `-`, so the two documents \
                         share one file; nothing was written or stamped for this one"
                ),
            }));
            continue;
        }

        if let Err(e) = sidecar::refuse_foreign_owner(
            scope_root,
            &sidecar_abs,
            &sidecar::owner_for(scope_root, art),
        ) {
            failed.push(json!({ "path": abs_path, "error": format!("{e:#}") }));
            continue;
        }

        let Ok(Some(row)) = crate::librarian::catalog::augmentation::get(cat, &id) else {
            failed
                .push(json!({ "path": abs_path, "error": "augmentation row vanished mid-sweep" }));
            continue;
        };

        if !confirm {
            exported.push(json!({ "path": abs_path, "sidecar": sidecar_rel }));
            continue;
        }

        let mut doc = sidecar::AugmentationSidecar::from_row(&row);
        doc.owner = Some(sidecar::owner_for(scope_root, art));
        // BEFORE the sidecar is written: `stamp_augmentation_declaration` below rewrites the
        // artifact in place, and failing there would leave a sidecar nothing declares.
        if let Err(e) = crate::librarian::util::refuse_write_through_symlink(art) {
            failed.push(json!({ "path": abs_path, "error": format!("{e:#}") }));
            continue;
        }
        // The ARTIFACT too, before its sidecar is written: a row below a link directory out of the
        // repository would otherwise get its sidecar written and its declaration stamped into the
        // OUTSIDE file (no `.git`: nothing at the door to stop it), or, with one, an orphan sidecar
        // and a refused stamp.
        if let Err(e) = crate::librarian::util::refuse_path_outside_root(art, scope_root, "stamp") {
            failed.push(json!({ "path": abs_path, "error": format!("{e:#}") }));
            continue;
        }
        // The sidecar is CREATED below `scope_root/docs/augmentations`; with that directory a
        // link out of the repository the file (and the directory) would land outside it.
        if let Err(e) = sidecar::confined_path(scope_root, &sidecar_rel, "write") {
            failed.push(json!({ "path": abs_path, "error": format!("{e:#}") }));
            continue;
        }
        if let Err(e) = sidecar::write(&sidecar_abs, &doc) {
            // One unwritable file must not abandon the rest of the sweep, and it matters
            // here because the rows this is rescuing may exist nowhere else.
            failed.push(json!({ "path": abs_path, "error": format!("{e:#}") }));
            continue;
        }
        match stamp_augmentation_declaration(
            std::slice::from_ref(&scope_root.to_path_buf()),
            art,
            &sidecar_rel,
        ) {
            Ok(()) => exported.push(json!({ "path": abs_path, "sidecar": sidecar_rel })),
            Err(e) => failed.push(json!({
                "path": abs_path,
                "error": format!("sidecar written but declaration not stamped: {e:#}")
            })),
        }
    }
    Ok((exported, failed, skipped))
}

/// Point an artifact's `expects_augmentation:` at its sidecar, preserving everything else.
///
/// Goes through `frontmatter::parse` + `frontmatter::write` rather than a line edit, because
/// that pair already owns the reserved-key and scalar-quoting rules a hand-written
/// `expects_augmentation: <path>` line would have to re-learn.
fn stamp_augmentation_declaration(
    roots: &[std::path::PathBuf],
    artifact: &std::path::Path,
    sidecar_rel: &str,
) -> Result<()> {
    // The write door's refusal BEFORE the read (`ReadDoor::text_for_write`).
    let content = crate::librarian::read_door::ReadDoor::new(roots.to_vec())
        .text_for_write(artifact)
        .map_err(crate::librarian::read_door::ReadError::into_anyhow)?;
    let stamped =
        crate::librarian::augmentation_sidecar::declaration_stamped(&content, sidecar_rel)?;
    crate::librarian::util::write_catalogued_file(roots, artifact, stamped)?;
    Ok(())
}

/// Opt-in repair: `export_augmentations`, the one `fix`. A dry run until `confirm=true`. Any
/// other value is refused in one line that names the value and the one accepted.
async fn run_fix(ctx: &ToolContext, fix: &str, root: Option<&str>, confirm: bool) -> Result<Value> {
    if fix != "export_augmentations" {
        return Err(LibrarianRecoverableError::new(format!(
            "unknown fix '{fix}': the one fix is 'export_augmentations'"
        )));
    }
    // The scope is mandatory because this WRITES and the catalog is machine-global. "Sweep-all"
    // means don't make me name each artifact, not cross into another repository.
    let scope_root = match root {
        Some(r) => std::path::PathBuf::from(r),
        None => match ctx.current_project.as_deref() {
            Some(cp) => cp.git_root.clone(),
            None => {
                return Err(LibrarianRecoverableError::new(
                    "fix=export_augmentations needs a scope — activate a project, \
                     or pass root=<repo root>. The catalog spans every repo indexed \
                     on this machine, and this fix writes files.",
                ))
            }
        },
    };
    let (exported, failed, skipped) = {
        let cat = ctx.catalog.lock();
        export_augmentation_sidecars(&cat, &scope_root, confirm)?
    };
    Ok(json!({
        "fix": "export_augmentations",
        "mode": if confirm { "applied" } else { "dry_run" },
        "root": scope_root.to_string_lossy(),
        "exported": exported,
        "failed": failed,
        "skipped": skipped,
        "totals": {
            "exported": exported.len(),
            "failed": failed.len(),
            "skipped": skipped.len(),
        },
        // The all-skipped arm comes FIRST because it is the one a misled reader
        // actually lands on: `sidecar_shape_drift` used to send them here, and
        // every one of its findings has a sidecar on disk by that check's own
        // precondition. Explaining the no-op where it happens beats explaining it
        // in a finding they may never re-read.
        "hint": if exported.is_empty() && !skipped.is_empty() {
            "Nothing written: every augmented artifact in scope already has a \
             declared sidecar, and this fix CREATES sidecars rather than refreshing \
             them. If you arrived here from sidecar_shape_drift, note that all of \
             its findings have a sidecar on disk — so this call could not have \
             repaired one. Establish which side is correct first; if it is the \
             catalog, delete the sidecar and re-run to republish its shape."
        } else if confirm {
            "Commit docs/augmentations/ and the stamped frontmatter together — the \
             sidecar is only a recovery path once it is in git."
        } else {
            "dry run: nothing written. Re-run with confirm=true. Run this on a \
             machine whose catalog still HOLDS the augmentations — it can only \
             export rows this catalog has."
        },
    }))
}

/// Group key for the `outside_roots_by_project` aggregate: the project root a
/// row's path implies.
///
/// Artifact paths are `<project>/docs/...` by convention, so the prefix before
/// the first `docs` component names the project. A path with no `docs`
/// component is a stray file rather than part of a docs tree; its parent
/// directory is the honest answer there, since nothing in the path identifies a
/// project to attribute it to.
///
/// This is deliberately a *reporting* key, not a managed-root lookup. It exists
/// so a truncated sample can still account for every row it dropped, and it
/// never decides whether a row is a violation.
fn outside_roots_group(path: &str) -> String {
    // Split the string, not a `PathBuf`. `input` is a catalog `abs_path`, forward-slash
    // by invariant (check #1) — but `PathBuf::push` re-joins with the NATIVE separator,
    // so the round-trip emitted `\home\u\work\proj` on Windows and this function was
    // producing the very spelling `check_backslash` exists to forbid.
    let mut end = None;
    let mut cursor = 0usize;
    for part in path.split('/') {
        if part == "docs" {
            end = Some(cursor);
            break;
        }
        cursor += part.len() + 1; // component plus the '/' that followed it
    }
    if let Some(end) = end {
        // `end` indexes the '/' before `docs`; slicing there drops the trailing separator.
        return path[..end.saturating_sub(1)].to_string();
    }
    match path.rsplit_once('/') {
        Some((parent, _)) => parent.to_string(),
        None => path.to_string(),
    }
}

/// Pulls every `(id, abs_path)` row once and runs seven per-row checks
/// (abs_path_must_be_absolute / backslash / ads_colon / dotdot /
/// missing_file / frontmatter_id_mismatch / outside_managed_roots). Single SQL
/// fetch + in-memory passes is cheaper than seven separate queries.
/// `abs_path_must_be_absolute` runs first because it is the gating shape check — a
/// relative-path row should be evicted, not further analyzed, so the managed-root
/// check is skipped for it (a relative path resolves under nothing, and reporting
/// both would be one defect wearing two names).
///
/// `roots` is the managed-root list from [`super::managed_roots`]. Empty means
/// the caller had no active project and no `[[roots]]`, in which case the
/// managed-root check is skipped entirely rather than flagging every row —
/// "no roots configured" is not evidence that any row is misplaced.
///
/// `known_elsewhere` is [`known_workspace_roots`]. An outside-roots row under
/// one of those is SCOPED OUT of the returned violations and counted into the
/// returned map instead — Ruling 17: the metric stays global, the worklist is
/// the active developer's. The caller owes folding that map into
/// `catalog_health.outside_roots_by_project` so the global count is unchanged —
/// still true of the fold itself, but a reader should not READ the count from that
/// map: below `Scope::All` it may show only the top roots by row count, and
/// `catalog_health.outside_roots_total` is the field that stays exact and
/// unconditional at every scope.
/// Pass an empty slice to get the pre-2026-08-27 behaviour of reporting every
/// firing row.
///
/// `scope` is a second, independent narrowing of the SAME finding
/// (`abs_path_outside_managed_roots`) applied only to a row `known_elsewhere`
/// did not already claim — a row can be scoped out by "another workspace knows
/// it" or by "it's outside the active scope", two different reasons the caller
/// is careful to keep nameable separately even though both retire the same
/// finding. **The two tallies are PRODUCED separately: this function's own
/// `scoped` return value is populated ONLY from the `known_elsewhere` match
/// above, and `scope.scoped_out()` is populated ONLY from `scope.admit`'s own
/// refusals — this function never writes to the other's map.** The caller
/// folds `scope.scoped_out().get("abs_path_outside_managed_roots")` into
/// `outside_scoped_by_project` (which starts as a clone of `scoped`, kept
/// under `outside_known_elsewhere_by_project` before the fold) for
/// `catalog_health.outside_roots_scoped_by_project` — one published map, both
/// reasons counted — while keeping the un-folded `scope.scoped_out()` value
/// around too, under `outside_scope_refused_by_project`, so the report's hint
/// text can still name each reason on its own (2026-09-09 review, round 2,
/// Important: an earlier revision folded the two together before the hint
/// text was built, so the
/// hint kept telling the reader every scoped-out row here "belongs to a
/// workspace this machine knows about" — false for the `scope.admit`-refused
/// half, which is unclaimed by construction and excluded for an unrelated
/// reason). The `check_frontmatter_id_matches_catalog` call below is a member of
/// the row-grain check family that feeds `row_checks_scoped_by_project` — its
/// `scope.admit` refusals land in `scope.scoped_out()` under that check's own
/// wire name (`frontmatter_id_mismatch` / `frontmatter_id_is_not_a_catalog_id`)
/// exactly like every other row-grain scan, and the caller folds them into the
/// same map. It is the outside-managed-roots finding above, not this one, that
/// stays out of that map.
/// (2026-09-09 review, Critical 1: an earlier revision of this comment claimed
/// the opposite, and the caller's code agreed with the comment, not with
/// Ruling 17 — the scope-refused count silently vanished from every
/// catalog_health aggregate.)
///
/// **This check is structurally vacuous by construction at the default
/// (`Project`/`Repo`) scope, EXCEPT for the relevance exemption.** `managed_roots`
/// always contains `cp.git_root` and `cp.abs_path`, so a row outside every managed
/// root is necessarily outside `scope`'s roots too — absent an exemption, every
/// firing row is claimed by either `known_elsewhere` or `scope.admit`'s refusal,
/// and `violations` gets none of them. That is intended: a row outside every
/// managed root is by definition not the active project's, and hiding it from the
/// default-scope report is the whole point of scoping. Two DIFFERENT routes now
/// reach `scope.admit` with a chance of `true` even at the default scope, from a
/// non-worktree session (2026-09-09 review round 1, Important 5 amended this
/// paragraph — it previously named only the first): (1) the `else if
/// scope.admit(...)` branch below is reachable for a MAIN-checkout row in a
/// worktree session (`scope`'s roots include `main_root`, `known_elsewhere` does
/// not claim it); (2) a `known_elsewhere` row that
/// `scope.known_elsewhere_row_is_relevant` accepts (cited from here AND a
/// declared umbrella member) now skips the `known_elsewhere` short-circuit
/// entirely and falls through to the same `scope.admit(...)` call — see that
/// branch's own inline comment. In either case, when `admit` returns `true`,
/// that row becomes a real Violation of this check like any other, so it DOES
/// reach the sample window below. A consequence, not fixed here (2026-09-09
/// review, round 2: softened — the prior wording claimed no exception): outside
/// those two routes, `limit`/`offset` on the outside-roots sample are inert at
/// the default scope — nothing reaches the window they page, because every
/// other firing row is claimed by `known_elsewhere` or refused by `scope.admit`,
/// never admitted — tracked as bug `a06de4dfc30c2e8d` (CLI half; this doc
/// comment is the source-level half of the same note).
fn scan_artifact_paths(
    conn: &rusqlite::Connection,
    roots: &[PathBuf],
    known_elsewhere: &[PathBuf],
    scope: &mut scope::DoctorScope,
) -> Result<(Vec<Violation>, std::collections::BTreeMap<String, usize>)> {
    // `ORDER BY abs_path` is load-bearing, not tidiness. The outside-roots
    // findings are sampled downstream, and without an ORDER BY the kept rows
    // are whatever prefix the planner happened to return — a set that can
    // change when an index is added or the DB is VACUUMed, with no content
    // change at all. A stable order is also what makes the `offset` parameter
    // mean anything. See
    // docs/issues/archive/2026-08-08-doctor-outside-roots-sample-is-unranked-and-unreachable.md
    //
    // `file_sha256` joins the projection for `check_row_behind_file`. It rides THIS
    // fetch rather than a second query for the reason the doc comment gives: one SQL
    // round trip plus in-memory passes is cheaper than a query per check.
    let mut stmt =
        conn.prepare("SELECT id, abs_path, file_sha256 FROM artifact ORDER BY abs_path")?;
    let rows: Vec<(String, String, String)> = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;

    let mut violations = Vec::new();
    let mut scoped: std::collections::BTreeMap<String, usize> = Default::default();
    for (id, abs_path, stored_sha) in &rows {
        let not_absolute = check_abs_path_must_be_absolute(id, abs_path);
        let is_absolute = not_absolute.is_none();
        // 2026-09-09 whole-branch review round 2, C3 (Critical): the five checks
        // below used to push unconditionally, with no `scope.admit` call at all —
        // so every one of them reported rows from EVERY repo the catalog has ever
        // indexed regardless of `scope`, contradicting `abs_path_outside_managed_
        // roots`'s own correct refusal of the very same rows a few lines down.
        // Confirmed at `scope="project"`: four of five reported findings named a
        // path belonging to another repo. Each is now routed through the same
        // `scope.admit` gate every other row-grain check in this file uses.
        if let Some(v) = not_absolute {
            if scope.admit(&v.check, id, abs_path) {
                violations.push(v);
            }
        }
        if let Some(v) = check_backslash(id, abs_path, "backslash_in_abs_path") {
            if scope.admit(&v.check, id, abs_path) {
                violations.push(v);
            }
        }
        if let Some(v) = check_ads_colon(id, abs_path) {
            if scope.admit(&v.check, id, abs_path) {
                violations.push(v);
            }
        }
        if let Some(v) = check_dotdot_segment(id, abs_path) {
            if scope.admit(&v.check, id, abs_path) {
                violations.push(v);
            }
        }
        if let Some(v) = check_missing_file(id, abs_path) {
            if scope.admit(&v.check, id, abs_path) {
                violations.push(v);
            }
        }
        // Reads the file, so it runs after the cheap string checks. A missing or
        // unreadable file yields None here — `check_missing_file` above already
        // owns that finding. Measured 115 ms to hash this whole catalog (4,943
        // files, 83.2 MB), which is why there is no mtime pre-filter in front of it.
        if let Some(v) = check_row_behind_file(scope.door(), id, abs_path, stored_sha) {
            if scope.admit(&v.check, id, abs_path) {
                violations.push(v);
            }
        }
        // Reads the file, so it runs after the cheap string checks. A missing or
        // unreadable file yields None here — `check_missing_file` above already
        // owns that finding.
        if let Some(v) = check_frontmatter_id_matches_catalog(scope.door(), id, abs_path) {
            if scope.admit(&v.check, id, abs_path) {
                violations.push(v);
            }
        }
        if is_absolute && !roots.is_empty() {
            if let Some(v) = check_outside_managed_roots(id, abs_path, roots) {
                // Belongs to a workspace this machine knows about (umbrella
                // sibling, or a repo the catalog has commits for)? Then it is
                // real, it is someone's, and it is not this developer's work.
                // Counted, not reported — UNLESS the row is BOTH cited from the
                // active project AND specifically an umbrella member (2026-09-09
                // review round 1, Important 5, a coordinator finding: this branch
                // used to short-circuit before `scope.admit` ever ran, so Task
                // 7's relevance exemption had no way to reach a `known_elsewhere`
                // row no matter how relevant it was). Naively swapping branch
                // order would be wrong instead — `known_elsewhere` is strictly
                // wider than "declared umbrella member" (it also includes every
                // `commits.git_root` the catalog has ever indexed), so
                // `known_elsewhere_row_is_relevant` checks umbrella membership
                // specifically, not `known_elsewhere` membership again.
                // E6b-R20: a row under a checkout whose rows are no longer kept is not counted
                // elsewhere either; `admit` below skips it without a tally.
                if !scope.skips_row_upkeep("abs_path_outside_managed_roots", abs_path)
                    && super::containing_root(known_elsewhere, Path::new(abs_path)).is_some()
                    && !scope.known_elsewhere_row_is_relevant(id, Path::new(abs_path))
                {
                    *scoped.entry(outside_roots_group(abs_path)).or_insert(0) += 1;
                } else if scope.admit("abs_path_outside_managed_roots", id, abs_path) {
                    violations.push(v);
                }
                // Outside the active scope too — tallied inside `scope` itself
                // under this check's own name, folded by the caller into
                // `outside_scoped_by_project` (not into `scoped` above: a
                // different question from "another workspace knows it").
            }
        }
    }
    Ok((violations, scoped))
}

/// Roots that belong to a workspace this machine KNOWS about, but which are not
/// managed roots of the active session.
///
/// This is the discriminator [`check_outside_managed_roots`]'s doc comment has
/// always described in prose — *"expected if it belongs to another workspace; a
/// defect if it should be under one of ..."* — and never computed. Without it the
/// check cannot separate the two, so it reported both and told the reader to sort
/// it out; measured 2026-08-27 on this machine, that was **401 of 516** findings,
/// 78% of the report.
///
/// Two sources, unioned, both already on hand:
///
/// - **Umbrella members.** If the active project declares an umbrella, its sibling
///   members are workspaces the user has explicitly grouped with this one. They are
///   the single largest bucket — 359 of 402 firing rows.
/// - **`commits.git_root`.** Every repo the librarian has ever indexed left rows
///   here (29 distinct roots at measurement). A path under one of them belongs to a
///   real, known checkout — 33 further rows.
///
/// What is left over is the finding worth a reader's attention: 10 rows under no
/// umbrella member and no repo the catalog has ever seen. Those are the ones
/// `doc(move)` / `doc(delete)` will refuse with nothing to point at.
///
/// Deliberately does NOT consult the filesystem. A row is scoped out for belonging
/// somewhere known, not for existing — `check_missing_file` already owns
/// disappearance, and conflating them would make one defect wear two names, which
/// is the same rule [`scan_artifact_paths`] applies to the relative-path case.
fn known_workspace_roots(ctx: &ToolContext, conn: &rusqlite::Connection) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();

    if let Some(name) = ctx
        .current_project
        .as_deref()
        .and_then(|c| c.umbrella.as_deref())
    {
        if let Some(u) = ctx.workspace.umbrellas.iter().find(|u| u.name == name) {
            for m in &u.members {
                let p = PathBuf::from(m);
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
    }

    // Best-effort: a catalog without a `commits` table (or an unreadable one) just
    // contributes no roots. This check is advisory, and failing the whole doctor
    // run over a missing aggregate would be worse than reporting a few extra rows.
    if let Ok(mut stmt) = conn.prepare(
        "SELECT DISTINCT git_root FROM commits WHERE git_root IS NOT NULL AND git_root <> ''",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for gr in rows.flatten() {
                let p = PathBuf::from(gr);
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
    }

    out
}

/// Every `artifact.abs_path` must resolve under some managed root.
///
/// This is exactly the precondition [`super::containing_root`] enforces for
/// `doc(move)` and `doc(delete)`, restated as an invariant so it is
/// observable *before* someone tries to move a file. It exists because it was
/// missing: `containing_root` could not match any catalog path on Windows
/// (WIN-30) — the catalog stores `//?/C:/...` while `current_project` holds
/// `\\?\C:\...` — and every other doctor check stayed green throughout,
/// because `check_backslash` was busy enforcing the very forward-slash form
/// that broke the comparison.
///
/// A firing row is not necessarily corrupt: a catalog spanning several
/// workspaces legitimately holds rows outside the active project's roots. The
/// detail therefore names the roots that were tried, so "belongs to another
/// workspace" is distinguishable from "drifted spelling" at a glance rather
/// than by re-deriving it.
fn check_outside_managed_roots(id: &str, abs_path: &str, roots: &[PathBuf]) -> Option<Violation> {
    if super::containing_root(roots, Path::new(abs_path)).is_some() {
        return None;
    }

    // Cap the root list: a large workspace registry would otherwise dominate
    // the report, and the first few are the ones a reader actually checks.
    // cap-class: RESULT_CAP doctor.listed_roots — probed
    const MAX_LISTED: usize = 5;
    let listed: Vec<String> = roots
        .iter()
        .take(MAX_LISTED)
        .map(|r| r.display().to_string())
        .collect();
    let elided = roots.len().saturating_sub(listed.len());
    let suffix = if elided > 0 {
        format!(" (+{elided} more)")
    } else {
        String::new()
    };

    Some(Violation::new(
        "abs_path_outside_managed_roots",
        Some(id.to_string()),
        abs_path,
        format!(
            "resolves under none of the {} managed root(s), so doc(move) and \
             doc(delete) will refuse this row. Expected if it belongs to another \
             workspace; a defect if it should be under one of: {}{}",
            roots.len(),
            listed.join(", "),
            suffix
        ),
    ))
}

/// `declared_root_missing`: a `[[project]]` in `.codescout/workspace.toml` declares a
/// `root` that does not resolve to a directory under the root that owns the file.
///
/// Sited beside [`check_outside_managed_roots`] because it is the same class of defect —
/// config state that no compile step, no test and no review ever sees. It is worse in one
/// respect: the file is gitignored, so it is per-machine and never appears in a diff.
///
/// **The failure it exists to catch, measured.**
/// `docs/issues/archive/2026-08-08-workspace-toml-mis-rooted-declared-sibling-repos-as-projects.md`:
/// a config authored for a `$HOME`-rooted session was persisted into `<repo>/.codescout/`,
/// so eight *sibling repos* stood declared as sub-projects of this workspace with roots
/// relative to the wrong base. All eight had `relative_root != "."`, so
/// [`crate::workspace::Workspace::memory_dir_for_project`] routed their memory writes into
/// `<repo>/.codescout/projects/<id>/memories` — answering the wrong question correctly, for
/// a month. `workspace(action="activate")` reported repo-rooted discovery the whole time, so
/// the two views of "what projects exist" disagreed and nothing said so out loud.
///
/// **Why the base and the config are read from one variable.** Declared `root` values are
/// relative to whichever directory owns the file. Candidate roots are probed in
/// [`super::managed_roots`] order (`git_root`, then `abs_path`) and the FIRST one actually
/// holding a `.codescout/workspace.toml` becomes the base every declaration is joined onto.
/// Deriving a base independently of the file is how a mis-rooted config gets validated
/// against the root it was mis-rooted *from*, and passes.
///
/// **A linked worktree is skipped on purpose.** The file is gitignored, so it does not
/// travel into `git worktree add`; discovery there falls back to the main checkout's copy —
/// the state `project_status` already labels `topology: "inherited"`. Reporting main's
/// declarations from each worktree would multiply one defect by the number of checkouts, and
/// the operator cannot repair it from here in any case. The skip is *stated* in
/// `catalog_health.declared_roots.note` rather than applied silently: a check that goes quiet
/// without saying why is indistinguishable from a check that passed, which is the
/// misleading-green this module exists to prevent. Unreadable and unparseable configs are
/// reported the same way, and for the same reason.
///
/// Reports only; there is no `fix=`. The right value for a wrong `root` is a fact about the
/// operator's disk layout, not something a repair can derive.
fn scan_declared_project_roots(ctx: &ToolContext) -> (Vec<Violation>, Value) {
    let Some(cp) = ctx.current_project.as_deref() else {
        return (
            Vec::new(),
            json!({
                "config": Value::Null,
                "note": "no active project resolved, so no workspace config was located — \
                         declared project roots were NOT checked",
            }),
        );
    };

    let mut candidates: Vec<&Path> = vec![cp.git_root.as_path()];
    if cp.abs_path != cp.git_root {
        candidates.push(cp.abs_path.as_path());
    }
    let located = candidates.into_iter().find_map(|root| {
        let path = crate::config::workspace::workspace_config_path(root);
        path.is_file().then_some((root, path))
    });

    let Some((base, config_path)) = located else {
        let note = if cp.main_root.is_some() {
            "no .codescout/workspace.toml in this linked worktree, so sub-project discovery \
             inherits the MAIN checkout's copy (the file is gitignored and does not travel). \
             Declared roots are main's to check — run doctor from the main checkout. NOT \
             checked here."
        } else {
            "no .codescout/workspace.toml under the active project, so nothing declares \
             sub-project roots — nothing to check"
        };
        return (Vec::new(), json!({"config": Value::Null, "note": note}));
    };

    let config_display = crate::util::fs::RepoPath::from_path(&config_path).into_string();
    // Through the read door, judged against the directory the config was found under.
    let text = match crate::librarian::read_door::ReadDoor::new(vec![base.to_path_buf()])
        .text(&config_path)
    {
        Ok(t) => t,
        Err(e) => {
            return (
                Vec::new(),
                json!({
                    "config": config_display,
                    "note": format!(
                        "unreadable ({e}) — declared roots were NOT checked. This is not a pass."
                    ),
                }),
            )
        }
    };
    let cfg: crate::config::workspace::WorkspaceConfig = match toml::from_str(&text) {
        Ok(c) => c,
        Err(e) => {
            return (
                Vec::new(),
                json!({
                    "config": config_display,
                    "note": format!(
                        "unparseable ({e}) — declared roots were NOT checked. This is not a pass."
                    ),
                }),
            )
        }
    };

    let base_display = crate::util::fs::RepoPath::from_path(base).into_string();
    let mut out = Vec::new();
    for entry in &cfg.projects {
        let declared = Path::new(&entry.root);

        // Absolute roots are checked first and separately, because `Path::join` DISCARDS the
        // base when the joined path is absolute — so an absolute declaration would be
        // validated against itself and pass, which is precisely the cross-repo
        // mis-declaration the field cannot express. Cross-repo grouping is an `[[umbrella]]`.
        if declared.is_absolute() {
            out.push(Violation::new(
                "declared_root_missing",
                None,
                config_display.clone(),
                format!(
                    "[[project]] id = \"{}\" declares an ABSOLUTE root = \"{}\". Sub-project \
                     roots are relative to the directory owning this file ({base_display}); an \
                     absolute value escapes the workspace, and a sibling repo declared this way \
                     routes every per-project memory write for `{}` into \
                     `<workspace>/.codescout/projects/{}/memories`. Cross-repo grouping belongs \
                     in an [[umbrella]], not a [[project]].",
                    entry.id, entry.root, entry.id, entry.id
                ),
            ));
            continue;
        }

        let resolved = base.join(declared);
        if resolved.is_dir() {
            continue;
        }
        let what = if resolved.exists() {
            "exists but is not a directory"
        } else {
            "does not exist"
        };
        out.push(Violation::new(
            "declared_root_missing",
            None,
            config_display.clone(),
            format!(
                "[[project]] id = \"{}\" declares root = \"{}\", which resolves to `{}` — that \
                 path {what}. Per-project memory for `{}` still routes to \
                 `<workspace>/.codescout/projects/{}/memories`, so writes land under a project \
                 root that is not there, while discovery reports the real tree — the two views \
                 of \"what projects exist\" disagree and nothing else says so. Either the entry \
                 is stale, or this config was authored for a different workspace root and \
                 persisted here; see \
                 docs/issues/archive/2026-08-08-workspace-toml-mis-rooted-declared-sibling-repos-as-projects.md. \
                 The file is gitignored, so no diff or review will ever show it to anyone.",
                entry.id,
                entry.root,
                crate::util::fs::RepoPath::from_path(&resolved).into_string(),
                entry.id,
                entry.id
            ),
        ));
    }

    let health = json!({
        "config": config_display,
        "declared": cfg.projects.len(),
        "missing": out.len(),
    });
    (out, health)
}

/// A Claude session id as it appears on disk: 8-4-4-4-12 hex, which is what `.buddy/<id>/`
/// directories and `.codescout/cc_session_id` carry. Narrow on purpose — `.buddy/` also holds
/// non-session entries (`memory/`, index files), and reading one of those as an author would
/// name a person who was never there.
fn is_session_id(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// A worktree directory's `.codescout/cc_session_id`, or `None`. The doctor reads it from every
/// entry under `.worktrees/` that git does not know, i.e. from trees nobody vouches for, so it is
/// a bounded regular-file read: a FIFO or a link to a device is "no id", not a held doctor run.
/// (The server's own start-up read of the file is bounded the same way.)
fn read_session_id_file(path: &Path) -> Option<String> {
    crate::util::fs::read_regular_text(path, crate::util::fs::MAX_SESSION_ID_FILE_BYTES).ok()
}

/// The roots of the worktrees git has registered, from `<main>/.git/worktrees/*/gitdir` (each
/// holds `<worktree root>/.git`), each passed through `canon`. An entry whose `gitdir` cannot be
/// read as a bounded regular file registers nothing.
fn registered_worktree_roots(
    worktrees_dir: &Path,
    canon: impl Fn(&Path) -> PathBuf,
) -> std::collections::BTreeSet<PathBuf> {
    let mut registered = std::collections::BTreeSet::new();
    if let Ok(entries) = std::fs::read_dir(worktrees_dir) {
        for e in entries.flatten() {
            let Some(text) = crate::util::fs::read_git_pointer(&e.path().join("gitdir")) else {
                continue;
            };
            if let Some(root) = Path::new(text.trim()).parent() {
                registered.insert(canon(root));
            }
        }
    }
    registered
}

/// Session ids a directory's own residue names: `.buddy/<id>/` entries and the contents of
/// `.codescout/cc_session_id`. Sorted and de-duplicated. These are gitignored per-session
/// files that a session writes into whatever directory it was running in, so the author of an
/// otherwise anonymous directory is GIVEN, not inferred from an mtime.
fn worktree_residue_sessions(dir: &Path) -> Vec<String> {
    let mut ids = std::collections::BTreeSet::new();
    if let Ok(entries) = std::fs::read_dir(dir.join(".buddy")) {
        for e in entries.flatten() {
            if let Some(name) = e.file_name().to_str() {
                if is_session_id(name) {
                    ids.insert(name.to_string());
                }
            }
        }
    }
    if let Some(text) = read_session_id_file(&dir.join(".codescout").join("cc_session_id")) {
        let id = text.trim();
        if is_session_id(id) {
            ids.insert(id.to_string());
        }
    }
    ids.into_iter().collect()
}

/// `unregistered_worktree_dir`: an entry under `<main repo>/.worktrees/` that git does not know
/// as a worktree — absent from `.git/worktrees/*/gitdir`, and so from `git worktree list`.
///
/// **Why it needs its own instrument.** The two tools a person would ask both report the
/// absence of the problem. `git worktree list` reports REGISTRATIONS and cannot see a directory
/// that was never registered or whose registration was pruned; `git status` honours
/// `.gitignore`'s `.worktrees/` and cannot see it either. Two correct instruments whose blind
/// spots coincide, so their agreement is one blind spot counted twice.
/// docs/issues/archive/2026-08-30-bench-worktree-deletion-recorded-as-done-never-happened.md
/// docs/issues/archive/2026-09-24-residual-detect-unregistered-worktree-dirs.md
///
/// **It regenerates, which is why a one-time cleanup was not a fix.** Measured 2026-09-02 and
/// again 2026-10-05: a different member each time (`audit-shards-t7`, then
/// `doctor-per-project-isolation`), each holding only a dead session's gitignored `.buddy/<id>/`
/// and no `.git`. Removing one closed a member, not the population.
///
/// **Resolves the MAIN checkout's `.worktrees/`, not the active root's.** A session running in a
/// linked worktree (`cp.main_root` is `Some`) must scan the directory that holds its siblings;
/// scanning its own root would find nothing and report a clean bill of health from the one place
/// that cannot see the problem. A registered worktree is read from `<main>/.git/worktrees/*/gitdir`
/// — the filesystem-only source [`crate::util::path_security::list_git_worktrees`] uses, but NOT
/// that function, which deliberately skips mutation-probe slots: a slot registered under
/// `.worktrees/` would be reported unregistered here.
///
/// Names the likely author when the residue carries one ([`worktree_residue_sessions`]); says so
/// when it does not, rather than guessing from a directory mtime.
///
/// Project grain, like [`scan_declared_project_roots`]: it reads only the active project's own
/// tree and emits `id: None`, so there is no foreign row for a scope gate to refuse. Reports
/// only; there is no `fix=`, because deleting a directory that may hold someone's unsaved work
/// is not a repair a report should perform.
fn scan_unregistered_worktree_dirs(ctx: &ToolContext) -> (Vec<Violation>, Value) {
    let Some(cp) = ctx.current_project.as_deref() else {
        return (
            Vec::new(),
            json!({
                "dir": Value::Null,
                "note": "no active project resolved, so no .worktrees/ was located — \
                         unregistered worktree dirs were NOT checked",
            }),
        );
    };
    let main = cp.main_root.as_deref().unwrap_or(cp.git_root.as_path());
    let wt_dir = main.join(".worktrees");
    let wt_display = crate::util::fs::RepoPath::from_path(&wt_dir).into_string();
    if !wt_dir.is_dir() {
        return (
            Vec::new(),
            json!({
                "dir": wt_display,
                "scanned": 0,
                "note": "no .worktrees/ directory under the main checkout — nothing to check",
            }),
        );
    }
    let git_dir = main.join(".git");
    if !git_dir.is_dir() {
        return (
            Vec::new(),
            json!({
                "dir": wt_display,
                "note": "the main checkout has no .git directory to read registrations from — \
                         unregistered worktree dirs were NOT checked. This is not a pass.",
            }),
        );
    }

    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let registered = registered_worktree_roots(&git_dir.join("worktrees"), canon);

    let Ok(entries) = std::fs::read_dir(&wt_dir) else {
        return (
            Vec::new(),
            json!({
                "dir": wt_display,
                "note": "the .worktrees/ directory is unreadable — unregistered worktree dirs \
                         were NOT checked. This is not a pass.",
            }),
        );
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();

    let mut out = Vec::new();
    for dir in &dirs {
        if registered.contains(&canon(dir)) {
            continue;
        }
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let sessions = worktree_residue_sessions(dir);
        let author = if sessions.is_empty() {
            "No session id is recorded in it (`.buddy/<id>/`, `.codescout/cc_session_id`), so its \
             author is not establishable — do not infer one from the directory's mtime, which \
             records its last entry change and not who made it."
                .to_string()
        } else {
            format!(
                "Likely author: session {} — read from its own `.buddy/<id>/` / \
                 `.codescout/cc_session_id` residue, so given rather than inferred. Check whether \
                 that session is still running before removing anything.",
                sessions
                    .iter()
                    .map(|s| format!("`{s}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        let has_git = if dir.join(".git").exists() {
            " It carries a `.git` entry, so it was once a worktree whose registration is gone \
             (pruned, or removed from `.git/worktrees/`)."
        } else {
            " It carries no `.git`, so it never was, or no longer is, a working tree."
        };
        out.push(Violation::new(
            "unregistered_worktree_dir",
            None,
            crate::util::fs::RepoPath::from_path(dir).into_string(),
            format!(
                "`.worktrees/{name}` is not a registered git worktree: it is absent from \
                 `.git/worktrees/*/gitdir`, so `git worktree list` does not show it, and \
                 `git status` does not either because `.worktrees/` is gitignored — two \
                 instruments whose blind spots coincide, which is why nothing else reports it.\
                 {has_git} {author} Inspect it, then remove it (`rm -r`) or re-register it \
                 (`git worktree add`); this check reports only and repairs nothing."
            ),
        ));
    }

    let health = json!({
        "dir": wt_display,
        "scanned": dirs.len(),
        "registered": dirs.len() - out.len(),
        "unregistered": out.len(),
    });
    (out, health)
}

/// 2026-09-09 whole-branch review round 2, C3 (Critical): this scan used to take
/// no `DoctorScope` parameter at all and pushed every firing row
/// unconditionally — so a project-scoped report named `commits.git_root`
/// drift from ANY repo the catalog has ever indexed, not just the active
/// project's. Now routed through the same `scope.admit` gate every other
/// row-grain check in this file uses. `id` is passed as `""`: a
/// `commits.git_root` row has no owning artifact, so there is nothing to look
/// up in `cited_from_here` even if this check were ever added to
/// `admits_relevance_exemption`'s allow-list (it is not, for the same reason
/// `cited_prefix_with_no_definer` is not: a bare root string is not an
/// artifact id).
fn scan_commits_git_root(
    conn: &rusqlite::Connection,
    scope: &mut scope::DoctorScope,
) -> Result<Vec<Violation>> {
    // `commits.git_root` carries normalized paths (since #66). A backslash
    // here is pre-migration drift, same shape as the artifact-side check
    // but without an artifact_id anchor.
    let mut stmt = conn.prepare("SELECT DISTINCT git_root FROM commits ORDER BY git_root")?;
    let roots: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<_>>()?;

    let mut violations = Vec::new();
    for root in &roots {
        if let Some(pos) = root.find('\\') {
            if !scope.admit("backslash_in_git_root", "", root) {
                continue;
            }
            violations.push(Violation::new(
                "backslash_in_git_root",
                None,
                root.clone(),
                format!("backslash at byte position {pos}"),
            ));
        }
    }
    Ok(violations)
}

/// Computes the would-be path of a worktree-scoped row in the MAIN repo:
/// `abs_path` re-rooted from `worktree_root` onto `main_root`. `None` if
/// `abs_path` is not actually under `worktree_root` — defensive; the only
/// caller invokes this after confirming ancestry via `is_linked_worktree`.
fn main_path_for(abs_path: &Path, worktree_root: &Path, main_root: &Path) -> Option<PathBuf> {
    let rel = abs_path.strip_prefix(worktree_root).ok()?;
    Some(main_root.join(rel))
}

/// The id a linked worktree's shadow file legitimately declares in its frontmatter: its
/// MAIN twin's. `None` when `abs_path` is not inside a linked worktree, or the main root
/// cannot be resolved.
///
/// Filesystem-only: an ancestor
/// walk for a `.git` *file*, then a re-root. That is what lets
/// [`check_frontmatter_id_matches_catalog`] use it without a connection, which it does not
/// have.
fn worktree_twin_id(abs_path: &Path) -> Option<String> {
    let worktree_root = abs_path
        .ancestors()
        .find(|a| current_project::is_linked_worktree(a))?;
    let main_root = current_project::worktree_main_root(worktree_root)?;
    let main_path = main_path_for(abs_path, worktree_root, &main_root)?;
    Some(ids::artifact_id_from_abs(&main_path))
}

fn check_backslash(id: &str, abs_path: &str, check_name: &str) -> Option<Violation> {
    abs_path.find('\\').map(|pos| {
        Violation::new(
            check_name,
            Some(id.to_string()),
            abs_path,
            format!("backslash at byte position {pos}"),
        )
    })
}

fn check_ads_colon(id: &str, abs_path: &str) -> Option<Violation> {
    // Exempt the Windows drive-letter slot (`C:`) from being flagged as an
    // NTFS alternate-data-stream selector. `drive_letter_prefix_len` already
    // accounts for the `//?/` verbatim marker `fs::canonicalize` prepends on
    // Windows, so the drive-letter colon isn't mistaken for a real ADS colon
    // (false positive on every Windows-indexed row otherwise).
    let prefix_len = crate::util::fs::drive_letter_prefix_len(abs_path).unwrap_or(0);
    let tail = &abs_path[prefix_len..];
    tail.find(':').map(|pos_in_tail| {
        let absolute_pos = pos_in_tail + prefix_len;
        Violation::new(
            "ads_colon_in_abs_path",
            Some(id.to_string()),
            abs_path,
            format!("colon at byte position {absolute_pos} (outside drive prefix)"),
        )
    })
}

fn check_dotdot_segment(id: &str, abs_path: &str) -> Option<Violation> {
    if abs_path.split('/').any(|seg| seg == "..") {
        Some(Violation::new(
            "dotdot_segment_in_abs_path",
            Some(id.to_string()),
            abs_path,
            "path contains a '..' segment",
        ))
    } else {
        None
    }
}

fn check_missing_file(id: &str, abs_path: &str) -> Option<Violation> {
    if std::path::Path::new(abs_path).exists() {
        None
    } else {
        Some(Violation::new(
            "missing_file",
            Some(id.to_string()),
            abs_path,
            "file does not exist on disk",
        ))
    }
}

/// The catalog's stored content hash must still describe the bytes on disk.
///
/// `doc(action="update")` writes the file at `:688` and upserts the row at `:725`.
/// When the catalog half fails, the row keeps the pre-edit `file_sha256` while the
/// file carries the edit. That state is reachable (a second connection holding
/// `BEGIN IMMEDIATE` past the 5 s `busy_timeout` produces it), and — until this
/// check — reported by nothing. `missing_file` is
/// adjacent and does not cover it: a changed file is present.
/// (`docs/issues/archive/2026-09-16-a-catalog-row-behind-its-file-is-repairable-but-invisible.md`)
///
/// **Named for what it OBSERVES, not for the bug that prompted it.** A failed
/// `update` and a write that never reaches the catalog at all — `edit_file`, native
/// `Edit`, `git checkout` — produce the identical row, and measured 2026-09-16 the
/// corpus is dominated by the second. The finding is useful for both (no reindex
/// rewrites an old-catalog row now); calling it `failed_update_divergence` would publish a
/// value correct in one frame under a name asserting another (`IC-24`).
///
/// **No `file_mtime` pre-filter, deliberately, and the bug file proposed one.**
/// Measured against the live catalog: hashing all 4,943 files (83.2 MB) costs
/// **115 ms**, against 25 ms for the filtered arm — a 90 ms saving for a selector
/// that `git checkout`, `touch -r`, `rsync --times` and any restore-from-backup can
/// defeat, because each preserves mtime across a content change. The filter's
/// false-negative count in that sample was 0 and that zero is *not* the argument:
/// a selector narrower than its population is this bug's own cluster
/// (`cluster/selector-narrower-than-its-population`), and 90 ms does not buy it.
/// Re-derive both arms before reintroducing one;
/// `knowledge-architecture-boundary-session-log:F-3` holds the method.
///
/// Three deliberate abstentions:
/// - **An unreadable or absent file** is [`check_missing_file`]'s finding. Reporting
///   it here too would inflate the count on rows a reindex cannot help.
/// - **An empty stored hash** is not a claim about content, so nothing is behind
///   anything — the row was written by a path that never hashed it. Measured: 0 such
///   rows live, and every one of doctor's own 70 `seed_artifact` fixtures is one, so
///   firing here would report the test corpus rather than the real one.
/// - **Equality** is silence, not a reported pass.
///
/// **The DETAIL asserts no direction and the NAME does — deliberately, and the split is
/// the point.** The predicate is `on_disk != stored_sha`, which is symmetric: it fires
/// when the row is behind its file AND when it is ahead of one. Both are reachable,
/// because the two writers order oppositely on purpose — `update` writes disk first, so
/// a failed upsert leaves the row BEHIND, while `create` writes the catalog first and
/// the file last (`create.rs:420` then `:459`, BUG-058: a failed upsert must leave no
/// orphan file), so a partially-written file there leaves the row describing content
/// that never fully landed — AHEAD, not behind. The detail line used to read *"the row
/// describes a previous version of this file"*, a per-row claim this predicate cannot
/// establish and which is false in exactly the `create` case. It now says the two
/// disagree and names the repair — true in both directions, and all the check knows.
///
/// **The name stays `row_behind_file`, and that is a judgement rather than an
/// oversight.** It is right for the dominant case — all 11 rows it fires on in
/// codescout today are non-librarian writes that left the row behind — and a check's
/// wire string is public vocabulary that `docs/issues/`, the guides and readers
/// matching on `doctor`'s JSON all quote, so a rename costs every citation to buy
/// precision about a case nobody has observed. An observed AHEAD instance is the
/// trigger to rename; until then the detail carries the honesty and the name carries
/// the convention.
///
/// **Classified as a DEFECT, not informational, and the call is deliberate.** The four
/// informational checks all report states that are normal and self-clearing — a claim
/// held by a live session, a bug under live edit. This one is neither: measured
/// 2026-09-16, codescout's own 6 diverged rows include `CLAUDE.md` and
/// `docs/conventions/what-green-is-evidence-for.md`, which had been behind their files
/// for an unbounded time because nothing reported them. Demoting it to informational
/// would re-create the exact complaint the bug is about — a repair that exists and is
/// never triggered.
fn check_row_behind_file(
    door: &crate::librarian::read_door::ReadDoor,
    id: &str,
    abs_path: &str,
    stored_sha: &str,
) -> Option<Violation> {
    if stored_sha.is_empty() {
        return None;
    }
    let bytes = door.bytes(std::path::Path::new(abs_path)).ok()?;
    let on_disk = crate::librarian::util::sha_of_bytes(&bytes);
    if on_disk == stored_sha {
        return None;
    }
    Some(Violation::new(
        "row_behind_file",
        Some(id.to_string()),
        abs_path,
        format!(
            "catalog holds {} but the file hashes to {} — the row and the file describe \
             different content. No reindex rewrites an old-catalog row; a checkout that has opted in \
             reads the file, so the stale row matters only to a reader of the old catalog",
            &stored_sha[..stored_sha.len().min(12)],
            &on_disk[..on_disk.len().min(12)]
        ),
    ))
}

/// Every artifact file's frontmatter `id:` must name the row that owns it.
///
/// Catalog identity is `id == artifact_id_from_abs(abs_path)`, so a move re-keys
/// the row — and before `ec9e63d0` the file kept asserting the id it was moved
/// away from, which resolves to nothing. Measured 2026-08-16: **all 78** unique
/// `^id:` values in `docs/issues/archive/` were stale, and none could be repaired
/// through any write tool (each carries a 16-hex id, so `edit_file`'s markdown and raw
/// routes both refuse it, and `doc(update)`'s `extra` cannot write `id`).
/// That is why the repair lives here.
///
/// **Two findings, not one, because the causes differ and so do the remedies.**
/// A declared value that is not a 16-hex catalog id was never minted by the catalog,
/// so no move produced it — `frontmatter_id_is_not_a_catalog_id`. Reporting those as
/// `frontmatter_id_mismatch` told the reader to look for a move that never happened,
/// and measured 2026-08-18 that was **3 of 6** live instances: two ADR/FDR template
/// placeholders and a `meetings-reranker` slug. The split is also what keeps the
/// repair safe, since `scan_frontmatter_id_mismatches` feeds `fix=repair_frontmatter_id`
/// and now sees only the stale-move rows.
///
/// Shape is tested with [`crate::util::librarian_guard::is_librarian_id`] rather than a
/// local regex, deliberately: it strips matching quotes, because a quoted id is 18
/// characters and once failed a raw length test — leaving 15 files in `docs/trackers/`
/// unguarded (BL-33). Re-deriving the predicate here would reintroduce that defect in a
/// second place.
///
/// Only a **present and differing** id is a violation. The four abstentions are
/// deliberate:
/// - **No `id:` at all** is not a false assertion, and stamping one would newly
///   subject the file to the librarian guard — `docs/trackers/archive/skill-frictions.md`
///   would stop accepting the `edit_file` workflow CLAUDE.md documents.
/// - **A missing file** is [`check_missing_file`]'s finding. Reporting it here too
///   would inflate the count on precisely the rows a repair cannot help.
/// - **Unparseable frontmatter** is left alone rather than guessed at.
/// - **A linked worktree's shadow declaring its MAIN twin's id** is correct, not drift —
///   see the block comment at the abstention itself.
fn check_frontmatter_id_matches_catalog(
    door: &crate::librarian::read_door::ReadDoor,
    id: &str,
    abs_path: &str,
) -> Option<Violation> {
    let content = door.text(std::path::Path::new(abs_path)).ok()?;
    let (fm, _) = crate::librarian::frontmatter::parse(&content).ok()?;
    let declared = fm?.id?;
    if declared == id {
        return None;
    }
    if !crate::util::librarian_guard::is_librarian_id(&declared) {
        return Some(Violation::new(
            "frontmatter_id_is_not_a_catalog_id",
            Some(id.to_string()),
            abs_path,
            format!(
                "frontmatter declares id '{declared}', which is not a 16-hex catalog id, so it \
                 was never minted by the catalog and no move produced it — the row's id is \
                 '{id}'. Common causes: a template placeholder, or a hand-written slug. \
                 `fix=repair_frontmatter_id` deliberately SKIPS this row: overwriting the value \
                 would destroy a placeholder, and stamping a 16-hex id newly subjects the file \
                 to the librarian guard. Decide by hand whether the file belongs in the catalog \
                 at all."
            ),
        ));
    }
    // A linked worktree's row legitimately declares its MAIN twin's id. `ensure_old_row` makes a
    // worktree session's row at the worktree path, so its id is the hash of that path, while the
    // file on disk is a checkout of the same commit and its frontmatter carries the main file's id.
    // Nothing moved. Reporting it as `frontmatter_id_mismatch` asserted a move that never
    // happened, and the detail text said so in as many words.
    //
    // The write half is why this is an abstention rather than a reworded finding. This
    // function feeds `scan_frontmatter_id_mismatches`, which feeds
    // `fix=repair_frontmatter_id`, whose only filter is path containment — and a worktree
    // sits UNDER its main checkout's root. `confirm=true` would therefore rewrite a tracked
    // file inside another session's live working tree; if that session then commits (the
    // entire point of a worktree), the worktree-path-derived id ships and becomes a
    // GENUINE mismatch once merged back. The repair would manufacture the defect it exists
    // to remove.
    //
    // Abstaining HERE is the whole guard, deliberately. A row that never becomes a
    // violation cannot reach the writer, so a second check inside `run_fix` would be
    // unreachable code — and an unreachable guard is one no planted violation can
    // exercise, which is the failure recorded as `knowledge-prompt-surface-compaction-session-log:F-5`.
    // The two sibling fixes each carry their own registration guard because each has a
    // reachable path that needs one; this one does not.
    //
    // Only the twin id is excused. A worktree file declaring some OTHER id still fires —
    // but that id is not necessarily post-move drift either: `id = sha256(abs_path)`, so
    // an id minted while the file's path was inside a *different* worktree or a second
    // clone is shaped identically to a genuinely stale post-move id, and this function has
    // no evidence (no git history, no roster of removed worktree roots) to tell them apart.
    // The message below states the disjunction rather than picking one — see
    // docs/issues/archive/2026-09-05-frontmatter-id-mismatch-asserts-a-move-for-worktree-minted-ids.md,
    // measured 8 of 8 live instances as the foreign-checkout cause, zero as an actual move.
    // docs/issues/archive/2026-08-19-repair-frontmatter-id-rewrites-files-in-registered-worktrees.md
    if worktree_twin_id(Path::new(abs_path)).as_deref() == Some(declared.as_str()) {
        return None;
    }

    Some(Violation::new(
        "frontmatter_id_mismatch",
        Some(id.to_string()),
        abs_path,
        format!(
            "frontmatter declares id '{declared}' but the catalog row is '{id}' — this id was \
             minted against a different absolute path, which happens two ways this check cannot \
             tell apart from shape alone: the row was MOVED and this file kept the id it was \
             moved away from (check `git log --follow --diff-filter=R -- <path>` to confirm), or \
             the file was authored in ANOTHER CHECKOUT — a worktree or second clone, possibly \
             since removed or merged — whose absolute path hashed to this id. \
             `fix=repair_frontmatter_id` rewrites `id:` to the catalog's value either way; only \
             the cause is uncertain, not the repair."
        ),
    ))
}

/// Every artifact file's frontmatter `status:` must agree with the row that owns it.
///
/// The **content** sibling of [`check_frontmatter_id_matches_catalog`]: same file/catalog
/// pair, different field. Until 2026-09-07 only the id half had an instrument, and the
/// asymmetry was less a coverage gap than a *measurability* one — a divergent status could
/// be stumbled over but never counted, so each fix to a write path shipped with nobody able
/// to say how much existing drift it left behind.
///
/// Two write paths produced exactly this, in opposite directions, and each was fixed alone:
/// `doc(action="link", rel="supersedes")` moved the row and never wrote the file (`05da2db7`),
/// and `edit_markdown` wrote the file and never moved the row
/// (`docs/issues/archive/2026-08-29-edit-markdown-frontmatter-desyncs-catalog-status.md`).
/// Neither fix reaches the other direction, and neither could report a population.
///
/// **Reports, never repairs — a judgement, not caution.** Which side is authoritative is not
/// decidable here. The project declares the file the source of truth, but at this layer a
/// hand-edited file and a stale row are indistinguishable, and the id sibling only earns its
/// repair because a move re-keys deterministically. So this names both values and leaves the
/// choice to the reader.
///
/// The abstentions mirror the id check's, for the same reasons:
/// - **No `status:` at all** asserts nothing false, and stamping one is a taxonomy decision.
/// - **A missing file** is [`check_missing_file`]'s finding — repeating it here would inflate
///   the count on precisely the rows nothing can repair.
/// - **Unparseable frontmatter** is left alone rather than guessed at.
fn check_frontmatter_status_matches_catalog(
    door: &crate::librarian::read_door::ReadDoor,
    id: &str,
    abs_path: &str,
    row_status: &str,
) -> Option<Violation> {
    let content = door.text(std::path::Path::new(abs_path)).ok()?;
    let (fm, _) = crate::librarian::frontmatter::parse(&content).ok()?;
    let declared = fm?.status?;
    if declared == row_status {
        return None;
    }
    Some(Violation::new(
        "frontmatter_status_mismatch",
        Some(id.to_string()),
        abs_path,
        format!(
            "frontmatter says status '{declared}' but the catalog row says '{row_status}' — the \
             file and the index disagree and neither reader sees a conflict, so a triage query \
             and the file itself answer differently with no error anywhere. REPORTED, NOT \
             REPAIRED: which side is right is not decidable from here — a write path that moved \
             the row without writing the file leaves the FILE correct, while a hand-edit the \
             catalog never saw leaves the ROW correct. Establish which changed last, then \
             edit the frontmatter `status:` of the file to the right value (`doc(action=\"update\")` \
             is refused on a checkout that has not opted in)."
        ),
    ))
}

/// The `frontmatter_status_mismatch` rows. Ordered by `abs_path` for the same reason
/// [`scan_artifact_paths`] is: a stable order is what makes a reported sweep reproducible,
/// and what lets two runs be diffed against each other.
///
/// A row whose `status` is NULL is skipped rather than compared against the empty string —
/// there is no declared value to disagree with, and reporting one would be a finding about
/// the schema rather than about drift.
///
/// Unlike [`scan_frontmatter_id_mismatches`] no `fix=` consumes this, so it carries no
/// check-name write guard: there is no repair for the filter to keep honest.
fn scan_frontmatter_status_mismatches(
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
) -> Result<Vec<Violation>> {
    let mut stmt = conn.prepare("SELECT id, abs_path, status FROM artifact ORDER BY abs_path")?;
    let rows: Vec<(String, String, Option<String>)> = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::new();
    for (id, abs_path, status) in &rows {
        let Some(status) = status.as_deref() else {
            continue;
        };
        let Some(v) = check_frontmatter_status_matches_catalog(scope.door(), id, abs_path, status)
        else {
            continue;
        };
        if !scope.admit("frontmatter_status_mismatch", id, abs_path) {
            continue;
        }
        out.push(v);
    }
    Ok(out)
}

/// Whether this row counts as "archived" for exposure purposes.
///
/// **Not status alone.** Measured 2026-08-20: of 465 citer rows a status-only filter
/// missed, statuses were `fixed 352 · closed 59 · draft 17 · unknown 12 · wontfix 11 ·
/// mitigated 10 · active 3 · done 1` — NONE said `archived`. This repo archives a file
/// by MOVING it into `docs/issues/archive/` or `docs/trackers/archive/`
/// (`docs/issues/_TEMPLATE.md` § archive trigger for a bug, `get_guide("librarian")`
/// § *Archiving / Moving Trackers* for a tracker) while `status:` keeps
/// meaning the bug/tracker
/// OUTCOME, not archival state. So archived-ness is encoded by location for roughly
/// 70% of this corpus's archived rows, and a status-only filter reads all of them as
/// live. A box entry never moves: it is archived by an `archived:` line in its frontmatter
/// ([`retired_where_it_lies`]).
///
/// **The status half is deliberately kept in parity with `link_scan/resolve.rs:61`'s
/// exact vocabulary (`"archived" | "superseded"`), not `HIDDEN_STATUSES`** (which adds
/// `retired` — zero live rows carry it today, but that is not a guarantee). Do not
/// "fix" this into `HIDDEN_STATUSES`: it would silently change the population this
/// function and `resolve()` agree on.
fn row_is_archived(abs_path: &str, status: &str, text: &str) -> bool {
    matches!(status, "archived" | "superseded") || retired_where_it_lies(abs_path, text)
}

/// Whether the document at `abs_path`, whose text is `text`, is retired by its place or by what
/// it says: under an `archive/` folder ([`in_archive_dir`], which reads no folder below
/// `docs/boxes/` as one), or carrying an `archived:` line in its frontmatter, as an archived box
/// entry does where it lies.
fn retired_where_it_lies(abs_path: &str, text: &str) -> bool {
    use crate::librarian::lifecycle::entry::KEY_ARCHIVED;
    in_archive_dir(Path::new(abs_path))
        || matches!(
            crate::librarian::frontmatter::parse(text),
            Ok((Some(fm), _)) if fm.extra.contains_key(KEY_ARCHIVED)
        )
}

/// `(defining file, token)` → how many OTHER files cite that entry.
///
/// **Keyed by the DEFINER, not by the bare token, because per-work-stream namespaces
/// reuse low numbers.** `F-1` is defined in every live session log. Folding all of their
/// citations under one `F-1` key lets one ledger's traffic arm another's entries — and
/// the previous defence against that, dropping any multi-definer token outright, traded
/// a false-positive for a silent exemption of the entire `F`/`W` population. Measured
/// 2026-08-21, before this change: all 32 rows of `entry_cited_from_outside_but_undeclared`
/// named some other prefix and **not one** named an `F` or `W` entry, while `entry_cite`
/// held 442 resolved entry-grain edges into 252 distinct `F`/`W` Statements. The fix is the
/// one this function's own comment named and declined — resolve the qualified form against
/// its specific definer — and what unblocked it was Layer 3b building the `by_stem`
/// vocabulary this now mirrors.
///
/// **A citation counts toward the definer it resolves to, by the table below**, so an entry
/// is gated on the exposure it has.
///
/// | citation | counts toward |
/// |---|---|
/// | a token this very file defines | nothing — SelfCite; the local definition wins |
/// | bare, exactly one definer | that definer, **active or archived** |
/// | bare, several definers, exactly one active | the active one |
/// | bare, several definers, zero or many active | nothing — Ambiguous |
/// | `<stem>:TOKEN`, stem names one file that defines it | that file — resolved precisely |
/// | `<qualifier>:TOKEN`, anything else | falls back to the bare rows above, on TOKEN |
///
/// A qualified citation names its target explicitly, so the active-vs-archived tie-break
/// never applies to it — exactly as `resolve`'s `[only]` arm does not consult `active`.
///
/// **The fallback row is where this function deliberately DIVERGES from `resolve`, and it
/// is not an oversight.** `resolve` answers "can this become an edge", so an unknown
/// qualifier is `CrossRepo` and stops there — edges cannot span workspaces. This function
/// answers "how exposed is this entry", and cross-repo exposure is real: [`call`]'s own
/// comment states that narrowing the metric to the active project "would understate real
/// cross-repo exposure and manufacture false negatives", which is why only the reported
/// worklist is scoped while the metric stays global. So an unknown qualifier, a colliding
/// stem, and a qualifier naming a file that lacks the entry all fall back to resolving the
/// token half — precisely the behaviour that predates this rewrite. The ONLY thing that
/// changed is that a qualifier uniquely naming a local definer now attributes there
/// instead of pooling into the bare token.
///
/// **This is a file-level count, not a citation-occurrence count, and that follows
/// from `extract()`'s own dedup rather than from a choice made here.**
/// `push_citation` keys on `(CitationKind, raw)` per document, so a file that mentions the
/// same bare token five times still contributes exactly one `Citation` to
/// `extract(text).citations`. Measured live while building the previous version: a fixture
/// citing `R-1` twice in prose produced ONE citation, not two — the brief it was built from
/// assumed occurrence-counting and its own test was wrong about the number for that reason.
/// What this computes is "how many other files reach this entry at least once", which is
/// the better exposure signal anyway: it stops one chatty file inflating an entry's reach.
/// Note the corollary of keying on `raw`: a file citing both `R-3` and
/// `reconnaissance-patterns:R-3` contributes two, because those are two distinct raws.
/// Unchanged by this rewrite, and called out so it is not mistaken for a regression.
///
/// **Exposure is a target-side count.** Which entry a citation came FROM requires
/// attribution and slugs; which entry it points AT does not — that is what let this
/// check, and the ones built on it, ship before the entry graph existed.
///
/// **Same-file citations are excluded, and that is load-bearing.** Measured
/// 2026-08-20: 407 of 1427 ledger citations (28.5%) sit above the first definition —
/// hand-maintained `## Index` rows. Counting them would let an entry's own index row
/// inflate its own exposure, which is a self-reference wearing exposure's clothes.
/// `link_scan` already classifies these `SelfCite`.
///
/// **Citations from archived artifacts do not count toward exposure** — see
/// [`row_is_archived`]. The DEFINING side is untouched by that filter: an archived file
/// still defines its token, and a unique archived definer still receives exposure.
/// Ruling 2026-08-20.
///
/// **Computed fresh from the files**, deliberately, and this is why the entry graph is
/// NOT read here even though it now holds the same resolutions: a check that reads a
/// materialized table reports on whatever the last scan left behind. `entry_cite` is the
/// right source for a *query*; it is the wrong source for a *gate*.
#[cfg_attr(not(test), allow(dead_code))]
fn entry_indegree(
    door: &crate::librarian::read_door::ReadDoor,
    conn: &rusqlite::Connection,
) -> Result<std::collections::BTreeMap<(String, String), usize>> {
    let mut stmt = conn.prepare("SELECT abs_path, status FROM artifact ORDER BY abs_path")?;
    let rows: Vec<(String, String, Option<RepoCopy>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, None)))?
        .collect::<rusqlite::Result<_>>()?;
    entry_indegree_over(door, rows)
}

/// The exposure corpus of a report (Ruling 17, E4d-R4): the population scans 25-44 read, NOT
/// narrowed by the requested scope: every member checkout from its own store (the derived
/// documents of each one served from its index, which every umbrella member is read for at every
/// scope) and the old catalog's rows of every other checkout. A document the old catalog does not
/// hold is priced, and so reaches the validity checks, like any other. A row of a checkout of the
/// session's repository (the session's own, its main checkout, a linked worktree at `scope=repo`)
/// carries its [`RepoCopy`]: those checkouts hold copies of one repository's documents, and the
/// exposure count treats the copies of one document as one definer ([`entry_indegree_over`]).
fn entry_indegree_of(
    scope: &scope::DoctorScope,
    conn: &rusqlite::Connection,
) -> Result<std::collections::BTreeMap<(String, String), usize>> {
    let corpus = scope.documents(
        conn,
        "SELECT id, abs_path, status FROM artifact ORDER BY abs_path",
        |_| true,
    )?;
    entry_indegree_over(
        scope.door(),
        corpus
            .into_iter()
            .map(|d| {
                let copy = repo_copy(scope.doc_source(), &d);
                (d.abs_path, d.status, copy)
            })
            .collect(),
    )
}

/// One copy of a document of the session's repository in the exposure corpus (E4d Task 3c): the
/// member checkout it is in, its path below that checkout, and whether that checkout is the
/// session's own.
struct RepoCopy {
    checkout: usize,
    rel_path: String,
    session: bool,
}

/// The [`RepoCopy`] of a corpus row, when it belongs to a member checkout of the session's
/// repository; `None` for every other row, a catalog row included.
fn repo_copy(docs: &DocSource, doc: &ScanDoc) -> Option<RepoCopy> {
    let checkout = doc.member?;
    let member = docs.member(checkout)?;
    if !member.session_repository {
        return None;
    }
    let rel_path = match &doc.names {
        Some(names) => names.rel_path.clone(),
        None => {
            super::rel_path_below(&member.root.to_string_lossy(), &doc.abs_path, cfg!(windows))?
        }
    };
    Some(RepoCopy {
        checkout,
        rel_path,
        session: member.session,
    })
}

/// [`entry_indegree`] over the corpus `rows`, each `(abs_path, status, copy)`, in `abs_path`
/// order. `copy` names a row that is one copy of a document of the session's repository
/// ([`RepoCopy`]; `None` for a catalog row).
///
/// Copies of one document are one definer (E4d Task 3c, review I2): a linked worktree and its
/// main checkout define the same entries, and counting both copies would make every shared entry
/// Ambiguous, for a citer in either copy and for a citer in another repository alike. Among the
/// copies of one `rel_path` that define a token, the citer's own copy counts, else the session's,
/// else the first. Definers in different repositories are left as they are: two repositories
/// defining a token stay Ambiguous, as for catalog rows, whatever the citer's repository or
/// qualifier. A catalog row carries no copies.
fn entry_indegree_over(
    door: &crate::librarian::read_door::ReadDoor,
    rows: Vec<(String, String, Option<RepoCopy>)>,
) -> Result<std::collections::BTreeMap<(String, String), usize>> {
    use crate::librarian::tools::link_scan::extract::{
        entry_sections_memoized as entry_sections, extract_memoized as extract, CitationKind,
    };

    // Which paths DEFINE which tokens, gathered up front so a same-file citation can
    // be excluded before it is counted rather than filtered back out after the fact.
    // Built from EVERY readable row regardless of archived-ness — that filter touches only
    // the CITING side; an archived definer still defines.
    let mut definer: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
        Default::default();
    // Paths that are NOT archived, for the bare-token active-vs-archived tie-break.
    let mut active_paths: std::collections::BTreeSet<String> = Default::default();
    // Qualifier vocabulary for `<stem>:<TOKEN>`, mirroring `Corpus.by_stem`'s build in
    // `link_scan::mod` — keyed on file stem, PUSHED rather than inserted, because stems
    // collide across directories and a collision must be reported rather than resolved.
    //
    // Built from every row INCLUDING ones that fail to read, unlike `definer` above. A
    // row present in the catalog is a file a qualifier could have meant; omitting it
    // would make a colliding stem look unique and resolve a citation to the wrong file.
    // Suppressing is the safe direction, so unreadable rows still occupy their stem.
    let mut by_stem: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    // (path, text, citable) — `citable` is false for archived rows, so a citation FROM
    // one of them is gathered here but never counted below.
    let mut bodies: Vec<(String, String, bool)> = Vec::new();
    // Path -> the copy of a session-repository document it is (empty when every row is a catalog row).
    let mut copy_of: std::collections::HashMap<String, RepoCopy> = Default::default();
    for (path, status, copy) in rows {
        if let Some(copy) = copy {
            copy_of.insert(path.clone(), copy);
        }
        if let Some(stem) = Path::new(&path).file_stem().and_then(|s| s.to_str()) {
            by_stem
                .entry(stem.to_string())
                .or_default()
                .push(path.clone());
        }
        let Ok(text) = door.text(std::path::Path::new(&path)) else {
            continue;
        };
        let citable = !row_is_archived(&path, &status, &text);
        if citable {
            active_paths.insert(path.clone());
        }
        for s in entry_sections(&text) {
            definer.entry(s.id).or_default().insert(path.clone());
        }
        bodies.push((path, text, citable));
    }

    // `paths` with the copies of one session-repository document collapsed to one, as seen by
    // `citer`: its own copy, else the session's, else the first. Sorted; every other path kept.
    let collapse = |paths: &mut dyn Iterator<Item = &String>, citer: &String| -> Vec<String> {
        let home = copy_of.get(citer).map(|c| c.checkout);
        let mut out: Vec<String> = Vec::new();
        let mut copies: std::collections::BTreeMap<&str, Vec<&String>> = Default::default();
        for path in paths {
            match copy_of.get(path) {
                Some(copy) => copies.entry(copy.rel_path.as_str()).or_default().push(path),
                None => out.push(path.clone()),
            }
        }
        for group in copies.into_values() {
            let pick = group
                .iter()
                .find(|p| Some(copy_of[p.as_str()].checkout) == home)
                .or_else(|| group.iter().find(|p| copy_of[p.as_str()].session))
                .unwrap_or(&group[0]);
            out.push((*pick).clone());
        }
        out.sort();
        out.dedup();
        out
    };

    // Bare-token resolution — `resolve`'s `EntryToken` arm, and the fallback every
    // unresolvable qualified form lands on. `None` means "contributes no exposure":
    // undefined, self-cited, or ambiguous.
    let resolve_bare = |token: &str, citer: &String| -> Option<String> {
        // Zero definers is `scan_undefined_entries`' question, not this one's — and
        // there would be no definer to key on regardless.
        let all = definer.get(token)?;
        if all.contains(citer) {
            return None; // the local definition wins — SelfCite, never exposure
        }
        // Copies of one session-repository document are one definer (see the doc comment);
        // a catalog row has no copies and keeps every definer.
        let collapsed: std::collections::BTreeSet<String>;
        let defs = if copy_of.is_empty() {
            all
        } else {
            collapsed = collapse(&mut all.iter(), citer).into_iter().collect();
            &collapsed
        };
        let mut it = defs.iter();
        match (it.next(), it.next()) {
            // Exactly one definer resolves even when archived — archived is not
            // nonexistent.
            (Some(only), None) => Some(only.clone()),
            (Some(_), Some(_)) => {
                let mut act = defs.iter().filter(|p| active_paths.contains(*p));
                match (act.next(), act.next()) {
                    (Some(one), None) => Some(one.clone()),
                    // Zero or many active definers: Ambiguous. `link_scan` reports it;
                    // nothing here guesses.
                    _ => None,
                }
            }
            _ => None,
        }
    };

    let mut deg: std::collections::BTreeMap<(String, String), usize> = Default::default();
    for (path, text, citable) in &bodies {
        if !citable {
            continue; // archived citers do not add exposure
        }
        for c in extract(text).citations {
            let (dst, token) = match c.kind {
                CitationKind::EntryToken => match resolve_bare(&c.raw, path) {
                    Some(dst) => (dst, c.raw.clone()),
                    None => continue,
                },
                CitationKind::CrossRepoToken => {
                    let Some((qualifier, token)) = c.raw.split_once(':') else {
                        continue;
                    };
                    // A qualifier naming exactly one local file that DEFINES the token is
                    // a within-repo qualified citation, and resolves precisely. This one
                    // row is the whole change; every other shape falls through.
                    // Copies of one session-repository file are one file here too.
                    let collapsed: Vec<String>;
                    let named: &[String] = match by_stem.get(qualifier) {
                        Some(paths) if !copy_of.is_empty() => {
                            collapsed = collapse(&mut paths.iter(), path);
                            &collapsed
                        }
                        Some(paths) => paths,
                        None => &[],
                    };
                    let precise = match named {
                        [only] if definer.get(token).is_some_and(|d| d.contains(only)) => {
                            Some(only.clone())
                        }
                        _ => None,
                    };
                    match precise {
                        // Qualified citation of your own file — SelfCite.
                        Some(only) if only == *path => continue,
                        Some(only) => (only, token.to_string()),
                        // Unknown qualifier (a genuine cross-repo reference), colliding
                        // stem, or a named file that lacks the entry. All fall back to the
                        // token half, which is what this function did before the rewrite —
                        // see the doc comment on why dropping them would manufacture false
                        // negatives the call site explicitly forbids.
                        None => match resolve_bare(token, path) {
                            Some(dst) => (dst, token.to_string()),
                            None => continue,
                        },
                    }
                }
                _ => continue,
            };
            *deg.entry((dst, token)).or_insert(0) += 1;
        }
    }

    Ok(deg)
}

/// Tokens this text defines more than once, with every defining line, sorted
/// by token.
///
/// Built on `entry_sections`, not `headings::parse` plus a local regex.
/// `entry_sections` (`link_scan/extract.rs:67-121`) already shares `def_re` and
/// the frontmatter-exclusion filter with `extract()`, and — unlike the
/// `DocExtract.definitions` this function must NOT read — does not dedupe:
/// `extract.rs:399` and `:440` both guard one `seen_defs` set on that path,
/// discarding a same-file duplicate before it reaches any consumer, which would
/// make this check's positive case unrepresentable. `entry_sections` emits one
/// `EntrySection` per matching heading with no such guard, so it is safe to
/// build a duplicate-detector on top of it. `bug-fix-session-log:F-99`.
///
/// A sub-heading that repeats its OWN entry's token is not a second definition
/// of it — `## A-28 — x` followed by nested `### A-28 — sub` is one entry with
/// a documenting sub-section, the shape every ledger in this repo that grew
/// past a one-line entry actually uses (`docs/trackers/prompt-hamsa-audit-log.md`
/// nests `### A-28` five times under its own `## A-28`). By the letter of
/// the entry-heading grammar (`## <ID> — <title>`) that sub-heading still
/// "defines" — level is not the discriminator there, and `entry_sections` and
/// `def_re` are unchanged — but promoting every such nest to "defined N times"
/// makes this check fire on 3 of 3 real ledgers on day one, none of them a
/// collision. So this function alone drops a definition that is strictly
/// DEEPER than, and lies inside the line span of, an earlier definition of the
/// SAME token: `EntrySection::level` plus `heading_line`/`end_line` bound the
/// nest with no new data. A genuine cross-host merge does not produce this
/// shape — both clones allocate from the ledger's existing entries and so land
/// at the SAME heading level (`body_entry_heading_level`,
/// `src/librarian/text/entry_section.rs` — the mode of the existing
/// `PREFIX-N` heading levels, cited by symbol name rather than line: the prior
/// citation, `append_entry.rs:203`, was displaced by the same commit that wrote
/// it, and named the wrong site even before that shifted; cited by symbol
/// name here for exactly that reason)
/// — so the case this check exists to catch survives the filter untouched.
fn duplicate_definitions(text: &str, prefixes: &[String]) -> Vec<(String, Vec<u32>)> {
    // The memoized forms, under their plain names: inside the report's `ExtractMemoScope` a
    // text is extracted once however many scans read it; anywhere else they are the plain calls.
    use crate::librarian::tools::link_scan::extract::entry_sections_memoized as entry_sections;
    use std::collections::BTreeMap;

    let mut by_id: BTreeMap<String, Vec<_>> = BTreeMap::new();
    for section in entry_sections(text) {
        // `section.id` is only ever produced by `def_re`'s `[A-Z]{1,3}-\d+` capture,
        // so it always contains a dash — `.next()` on a non-empty split is never
        // `None`, and there is no dashless case for an `else` arm to guard.
        let prefix = section.id.split('-').next().unwrap();
        if !prefixes.iter().any(|p| p == prefix) {
            continue;
        }
        by_id.entry(section.id.clone()).or_default().push(section);
    }

    let mut out = Vec::new();
    for (id, mut sections) in by_id {
        sections.sort_by_key(|s| s.heading_line);
        // `kept_spans` holds every SURVIVING (non-nested) definition seen so far
        // for this token, as (level, end_line). A candidate is nested — and so
        // not a redefinition — only when it is strictly deeper than some earlier
        // survivor AND its heading line still falls inside that survivor's span;
        // a same-level duplicate never matches this, however close the lines are.
        let mut kept_spans: Vec<(usize, u32)> = Vec::new();
        let mut kept_lines: Vec<u32> = Vec::new();
        for section in &sections {
            let nested = kept_spans.iter().any(|&(level, end_line)| {
                section.level > level && section.heading_line <= end_line
            });
            if !nested {
                kept_spans.push((section.level, section.end_line));
                kept_lines.push(section.heading_line);
            }
        }
        if kept_lines.len() > 1 {
            out.push((id, kept_lines));
        }
    }
    out
}
/// Tokens whose `| PREFIX-N |` INDEX-TABLE row appears more than once, with every
/// row's line, sorted by token.
///
/// The params-ledger half of `entry_defined_twice`. `duplicate_definitions` reads
/// `## PREFIX-N` headings only, so a ledger whose body carries an index TABLE and no
/// headings produced no `EntrySection` and a duplicated id there was invisible —
/// `docs/issues/2026-09-24-residual-params-ledger-cross-host-high-water.md`. The
/// surface is the same one `body_claimed_indices` (`text/entry_section.rs`) counts
/// toward allocation: the leading cell of a table row, optionally wrapped in
/// backticks, bold or link brackets.
///
/// Rows are compared within ONE contiguous table, never across tables: a ledger may
/// list an id in an index and again in an analysis table (`docs/trackers/operator-rules.md`
/// does, for OP-1..OP-4 — measured as a false positive on the real corpus before this
/// was scoped), while a merge collision puts both rows into the same table.
/// Rows are compared with rows only, never with headings: a prose ledger that keeps
/// both a `## A-1` section and an `| A-1 |` index row is the documented flow, not a
/// duplicate. Lines inside YAML frontmatter and fenced code blocks are not rows.
fn duplicate_index_rows(text: &str, prefixes: &[String]) -> Vec<(String, Vec<u32>)> {
    use std::collections::BTreeMap;
    let Ok(re) = regex::Regex::new(r"^\|[ \t]*[`*\[]*([A-Z]{1,3})-(\d+)\b") else {
        return Vec::new();
    };
    let mut dups: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    // Rows of the CURRENT contiguous table only. A ledger may legitimately list the
    // same id in several tables (an index, then analysis tables — `operator-rules.md`
    // lists OP-1..OP-4 twice); a merge collision puts both rows into ONE table, so
    // the comparison resets whenever a non-table line intervenes.
    let mut table: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut flush = |table: &mut BTreeMap<String, Vec<u32>>| {
        for (id, lines) in std::mem::take(table) {
            if lines.len() > 1 {
                dups.entry(id).or_default().extend(lines);
            }
        }
    };
    let mut in_frontmatter = false;
    let mut fence: Option<char> = None;
    for (i, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if i == 0 && line.trim_end() == "---" {
            in_frontmatter = true;
            continue;
        }
        if in_frontmatter {
            if line.trim_end() == "---" {
                in_frontmatter = false;
            }
            continue;
        }
        if let Some(c) = trimmed
            .chars()
            .next()
            .filter(|c| (*c == '`' || *c == '~') && trimmed.starts_with(&c.to_string().repeat(3)))
        {
            flush(&mut table);
            match fence {
                None => fence = Some(c),
                Some(open) if open == c => fence = None,
                Some(_) => {}
            }
            continue;
        }
        if fence.is_some() {
            continue;
        }
        if !trimmed.starts_with('|') {
            flush(&mut table);
            continue;
        }
        if let Some(c) = re.captures(line) {
            if prefixes.iter().any(|p| p == &c[1]) {
                table
                    .entry(format!("{}-{}", &c[1], &c[2]))
                    .or_default()
                    .push(i as u32 + 1);
            }
        }
    }
    flush(&mut table);
    dups.into_iter().collect()
}

/// `entry_defined_twice`: one ledger defines the same `PREFIX-N` token twice.
///
/// This is what a cross-host merge produces. Two clones read their own committed
/// `entry_high_water_<PREFIX>`, allocate the same id, and the merge lands two
/// `## PREFIX-N — <title>` headings in one file, at the SAME heading level —
/// `docs/issues/archive/2026-08-31-append-entry-high-water-mark-collides-across-hosts.md`.
/// It is not the only cause a same-level duplicate can have (a hand-edited
/// ledger or a bad cherry-pick reach the same shape), so the detail below
/// describes what the state IS rather than asserting the merge as certain.
/// `duplicate_definitions` already excludes the shape that is NOT a collision:
/// a sub-heading nested inside its own entry, at a strictly deeper level and
/// within that entry's span (`## A-28` documented by nested `### A-28`), which
/// is the shape every real ledger in this repo that grew past a one-line entry
/// actually uses.
///
/// Unreachable at two independent layers before this check, which is why neither
/// `link_scan` nor `scan_undefined_entries` reports it: the extractor de-duplicates
/// definitions at parse time, and `resolve.rs`'s `EntryToken` arm short-circuits to
/// `SelfCite` whenever a definer shares the citing artifact's id — the commonest
/// citation shape inside a ledger.
///
/// Scope is ONE artifact. A token defined in both a live ledger and its archive
/// companion is the compaction ladder working; cross-artifact duplication is
/// `link_scan`'s `ambiguous` and `prefix_conflicts`.
///
/// Read-only; there is no `fix=`. Renumbering rewrites a citable token, which
/// silently re-points every existing citation — a separate decision.
fn scan_entry_defined_twice(
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
) -> Result<Vec<Violation>> {
    let rows = scope.documents(
        conn,
        "SELECT a.id, a.abs_path FROM artifact a \
         WHERE a.missing_since IS NULL ORDER BY a.abs_path",
        |_| true,
    )?;

    let mut out = Vec::new();
    for doc in rows {
        let Some(text) = scope.read_text(&doc.abs_path) else {
            continue;
        };
        let prefixes = crate::util::librarian_guard::declared_entry_prefixes(&text);
        if prefixes.is_empty() {
            continue;
        }
        // Headings first, then `| PREFIX-N |` index rows: a params ledger carries its
        // committed ids in an index table and no headings, so heading detection alone
        // never sees its duplicates.
        let found = duplicate_definitions(&text, &prefixes)
            .into_iter()
            .map(|(t, l)| (t, l, ""))
            .chain(
                duplicate_index_rows(&text, &prefixes)
                    .into_iter()
                    .map(|(t, l)| (t, l, " (as `| PREFIX-N |` index-table rows)")),
            );
        for (token, lines, surface) in found {
            if !scope.admit_doc("entry_defined_twice", &doc) {
                continue;
            }
            let lines_str = lines
                .iter()
                .map(|l| l.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            out.push(doc.violation(
                "entry_defined_twice",
                format!(
                    "`{token}` is defined {} times{surface} in this ledger, at lines {lines_str}. \
                         Every citation of `{token}` binds the EARLIER of these definitions — \
                         `extract()`'s `seen_defs` keeps the first heading in file order and \
                     discards the rest — whichever one the citer actually meant, and \
                     nothing else reports this state. The commonest cause is a cross-host \
                     merge: two clones each allocated `{token}` from their own committed \
                     `entry_high_water_` mark before either saw the other's commit. If \
                     that is what happened here, give the LATER entry a fresh id; never a \
                     suffix (`{token}b` is not a valid token and can be neither defined nor \
                     cited), and re-point citations that meant it. If it was not a merge — \
                     a hand-edit or a bad cherry-pick reach the same shape — resolve \
                     whichever definition is stale before renumbering anything.",
                    lines.len()
                ),
            ));
        }
    }
    Ok(out)
}

/// `entry_prefix_declared_twice`: two artifacts in one repository own the same prefix.
///
/// A bare `PREFIX-N` citation binds whichever ledger defines `PREFIX-N`, so two owners
/// capture each other's citations silently — the `T` collision
/// (docs/issues/archive/2026-08-18-three-ledgers-own-prefix-t-kept-apart-only-by-zero-padding.md).
/// `doc(create)`, `doc(update)` and `rekey_prefix` all refuse a taken prefix
/// (`augmentation::refuse_taken_prefixes`), so what reaches this check is the population no
/// write path mediates: hand-edited frontmatter, a merge, or a declaration older than the
/// guard. The check that runs when nobody is worried, for the path the guard cannot see.
///
/// **Different question from `link_scan`'s `prefix_conflicts`**, which needs a declared prefix
/// with two active DEFINERS. A second ledger that has declared a prefix and defined nothing
/// yet is invisible there, and it is exactly the state the guard exists to stop at birth.
///
/// Ownership shares its whole definition with the guard — `claimed_prefixes` (both
/// `entry_prefix` and `external_prefix`), `SHARED_ENTRY_PREFIXES`, per-repository grouping,
/// archived artifacts counted — so the two cannot disagree about what a collision is.
///
/// Row grain: one finding per declaring artifact, each naming its rivals, so whichever file a
/// reader opens says where the other owner is. Read-only; there is no `fix=`. Which ledger
/// keeps the prefix is a content decision, and the repair (`rekey_prefix`) moves citations.
fn scan_entry_prefix_declared_twice(
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
) -> Result<Vec<Violation>> {
    use crate::librarian::text::entry_section::{claimed_prefixes, SHARED_ENTRY_PREFIXES};

    let rows = scope.documents(
        conn,
        "SELECT a.id, a.abs_path FROM artifact a \
         WHERE a.missing_since IS NULL ORDER BY a.abs_path",
        |_| true,
    )?;

    // (repository root, prefix) -> every document claiming it there.
    let mut owners: std::collections::BTreeMap<(PathBuf, String), Vec<ScanDoc>> =
        std::collections::BTreeMap::new();
    for doc in rows {
        let Some(text) = scope.read_text(&doc.abs_path) else {
            continue;
        };
        let Ok((Some(fm), _)) = crate::librarian::frontmatter::parse(&text) else {
            continue;
        };
        let claimed: Vec<String> = claimed_prefixes(&fm.extra)
            .into_iter()
            .filter(|p| !SHARED_ENTRY_PREFIXES.contains(&p.as_str()))
            .collect();
        if claimed.is_empty() {
            continue;
        }
        let dir = Path::new(&doc.abs_path).parent().unwrap_or(Path::new("."));
        let root = crate::librarian::current_project::lookup_git_root(dir)
            .unwrap_or_else(|| dir.to_path_buf());
        for prefix in claimed {
            let list = owners.entry((root.clone(), prefix)).or_default();
            if !list.iter().any(|d| d.id == doc.id) {
                list.push(doc.clone());
            }
        }
    }

    let mut out = Vec::new();
    for ((_, prefix), claimants) in owners {
        if claimants.len() < 2 {
            continue;
        }
        for doc in &claimants {
            if !scope.admit_doc("entry_prefix_declared_twice", doc) {
                continue;
            }
            // Ruling P15: each rival as a detail names a document, by its `rel_path` on the
            // derived path (G6) and by its absolute path on the old one, as it did.
            let rivals = claimants
                .iter()
                .filter(|d| d.id != doc.id)
                .map(ScanDoc::shown_path)
                .collect::<Vec<_>>()
                .join(", ");
            out.push(doc.violation(
                "entry_prefix_declared_twice",
                format!(
                    "`{prefix}` is also claimed in this repository by {rivals}. A prefix has \
                     one owner per repository: a bare `{prefix}-N` citation binds whichever \
                     ledger defines `{prefix}-N`, so these capture each other's citations \
                     silently. The write paths refuse this, so the second claim arrived by a \
                     hand edit, a merge, or predates the guard. Decide which artifact keeps \
                     `{prefix}`, then move the other with rekey_prefix — dry run first; its \
                     refusal lists free alternatives. `F` and `W` are the only shared family."
                ),
            ));
        }
    }
    Ok(out)
}

/// Cross-file citations below which a Statement is not worth anyone's attention.
///
/// Shared, on purpose, by every check in this family (Tasks 5-7): two checks producing
/// work independently is how a backlog becomes the steady state — as of June 2025 more
/// than 604,000 English Wikipedia pages carried at least one `{{citation needed}}`.
/// Also a guess; re-tune from the first month's output.
// cap-class: RESULT_CAP doctor.exposure_threshold — probed
const EXPOSURE_THRESHOLD: usize = 5;

/// A declared `conditional` whose named event may already have fired.
///
/// **Reports a worklist, never a verdict.** Selection is syntactic and cheap — a
/// section's own `**Valid:**` line, above the exposure gate; whether the condition
/// actually fired is the reader's judgement, and always will be. The `detail` carries
/// the condition text so it can be adjudicated without reopening the file.
///
/// **Gated on `EXPOSURE_THRESHOLD`, not run over every conditional entry.** A
/// conditional nobody is citing is not worth anyone's attention. `indegree` is computed
/// once per `doctor` run by [`entry_indegree`] and shared with the checks that follow,
/// so the population is priced consistently rather than recomputed per check.
///
/// **A malformed `**Valid:**` is swallowed here, not reported here.** That is
/// [`scan_validity_unparseable`]'s business; reporting it here too would duplicate the
/// finding, and staying silent here is what keeps the two checks from ever disagreeing
/// about the same defect.
///
/// **Truncates each section with [`declared_section_text`](crate::librarian::statements::declared_section_text)** before parsing, so a
/// parent entry with no declaration of its own never inherits a nested child's.
///
/// **The worklist is scoped by [`scope::DoctorScope`]; `indegree` is not, per Ruling 17.**
/// A row `scope.admit` refuses is dropped from this function's own return, never from
/// `indegree` — exposure stays a corpus-wide property so a conditional's priority does
/// not change depending on which repo the reader happens to be standing in. No active
/// project means `DoctorScope` admits everything, so this narrowing is a no-op outside a
/// project checkout.
///
/// Read-only; there is no `fix=`. Discharging a conditional means judging whether the
/// named event happened, which only a reader can do.
fn scan_conditional_past_due(
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
    indegree: &std::collections::BTreeMap<(String, String), usize>,
) -> Result<Vec<Violation>> {
    use crate::librarian::statements::{declared_section_text, parse_validity, Validity};
    // The memoized forms, under their plain names: inside the report's `ExtractMemoScope` a
    // text is extracted once however many scans read it; anywhere else they are the plain calls.
    use crate::librarian::tools::link_scan::extract::entry_sections_memoized as entry_sections;

    let rows = scope.documents(
        conn,
        "SELECT id, abs_path, status FROM artifact ORDER BY abs_path",
        |_| true,
    )?;

    let mut out = Vec::new();
    // `(file, entry id)` pairs already tallied as withheld. A file with a duplicated heading
    // (`## R-3` twice) yields two `EntrySection` instances sharing one exposure; the reported
    // rows are deliberately NOT deduplicated here (that is `scan_entry_defined_twice`'s
    // finding), but the withheld COUNT is of entries, so each is counted once.
    let mut withheld_seen = std::collections::HashSet::<(String, String)>::new();
    for doc in &rows {
        let (path, status) = (doc.abs_path.clone(), doc.status.clone());
        // An archived row is excluded from the REPORTED population, mirroring what
        // `entry_indegree` already does on the citing side (Ruling 15/16) — otherwise
        // an archived definer is reported here carrying the exposure its active twin
        // earned, which is the double-attribution Ruling 14 exists to prevent,
        // surviving one layer down. MF-2, 2026-08-20.
        let Some(text) = scope.read_text(&path) else {
            continue;
        };
        if row_is_archived(&path, &status, &text) {
            continue;
        }
        let sections = entry_sections(&text);
        for s in &sections {
            // Keyed by (defining file, token): `F-1` is defined in every session log,
            // so a bare-token lookup would price this entry on other ledgers' traffic.
            let exposure = indegree
                .get(&(path.clone(), s.id.clone()))
                .copied()
                .unwrap_or(0);
            let declared = declared_section_text(s, &sections);
            // A malformed declaration is `validity_unparseable`'s business, not this
            // check's — swallowing it here would hide it, reporting it here would
            // duplicate it.
            let Ok(Some(Validity::Conditional { condition })) = parse_validity(&declared) else {
                continue;
            };
            // The floor is applied AFTER the class test, not before it: what it
            // withheld is a count of CANDIDATES (declared conditional entries), and
            // counting at the old position would tally every below-floor entry in
            // the catalog whatever it declares. Counted before `scope.admit` and split
            // in/out of scope by `would_admit` — see `summary.below_exposure_floor`.
            if exposure < EXPOSURE_THRESHOLD {
                if withheld_seen.insert((path.clone(), s.id.clone())) {
                    scope.note_below_floor_doc("entry_conditional_past_due", doc);
                }
                continue;
            }
            // Exposure stays global — `entry_indegree` is not scoped, and must not
            // be, per Ruling 17 (MF-1's fix on the reported population, not the
            // metric). Only the emitted worklist is limited to the active project,
            // so a developer standing in one repo is not handed another repo's
            // finding to act on. A row `scope.admit` refuses never becomes a
            // Violation, so `summary.total` cannot count it — announced instead via
            // `catalog_health.entry_validity_scoped_by_project`, folded from
            // `scope.scoped_out()` at the call site.
            if !scope.admit_doc("entry_conditional_past_due", doc) {
                continue;
            }
            out.push(doc.violation(
                "entry_conditional_past_due",
                format!(
                    "{} (exposure {exposure}) is conditional on: {condition} — check \
                     whether that has happened; this is a worklist, not a verdict",
                    s.id
                ),
            ));
        }
    }
    Ok(out)
}

/// Horizon, in days, past a `dated` Statement's declared date before it counts as stale.
///
/// **A guess, not a measurement — 30 days, roughly a work-month.** There is no dataset
/// yet of how long a `dated` Statement actually stays true; re-tune this once
/// `entry_dated_stale` has produced a month of worklist resolutions to look at (how many
/// flagged entries turned out to actually be stale vs still true at the horizon).
///
/// **Deliberately not the deleted `FRESHNESS_HORIZON_DEFAULT`.** That constant measured
/// commit distance (`topo_distance_from_head`) — a different axis from calendar days —
/// and its own doc comment recorded that every call site passed `None`, so it was never
/// exercised before being removed for having no consumer. Reviving it here under a new
/// name would just recreate an unexercised default; this is a fresh guess on a fresh
/// axis, and it says so.
const VALIDITY_HORIZON_DAYS: i64 = 30;

/// Days since the Unix epoch (1970-01-01) for a `YYYY-MM-DD` string. `None` if `iso` is
/// not a valid calendar date in that exact form (covers both a malformed shape and a
/// shape-valid-but-impossible date like `2020-13-45` — `iso_re()` in `statements.rs`
/// only checks digit shape, not calendar validity).
///
/// Uses `chrono`, which is already a workspace dependency (`chrono::Utc::now()` appears
/// earlier in this same file's `call()`, and at `tools/update.rs:405`) — not a
/// hand-rolled civil-date algorithm. A third hand-rolled date implementation next to a
/// working `chrono` dependency is not worth the maintenance surface.
fn iso_to_epoch_days(iso: &str) -> Option<i64> {
    let d = chrono::NaiveDate::parse_from_str(iso, "%Y-%m-%d").ok()?;
    let epoch = chrono::NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
    Some((d - epoch).num_days())
}

/// Declared `dated` Statements past [`VALIDITY_HORIZON_DAYS`], **ranked by exposure
/// descending**.
///
/// **The ranking is load-bearing, not a nicety.** A decayed fact nothing cites costs
/// nothing; one cited from a promoted skill costs a lot. An unranked list of every dated
/// entry past the horizon is thousands of rows and will be ignored — the same outcome as
/// not shipping the check, at higher cost.
///
/// **The sort key is TOTAL: `(Reverse(exposure), path, id)`.** No two rows can compare
/// equal (an entry id is unique within its own path), so the output is deterministic by
/// construction rather than by leaning on an implicit stable-sort guarantee. See the
/// comment at the sort call for the measured reasoning: several smaller/less-adversarial
/// tie shapes failed to expose a stable-vs-unstable difference before a 33-entry
/// alternating-exposure fixture did.
///
/// **Declared `dated` only — parsed with `parse_validity`, never `resolve_validity`.**
/// `resolve_validity`'s default-is-decay behavior treats an UNDECLARED entry as `dated
/// <fallback>`, which is exactly the guessed age this check must not produce. An entry
/// with no declaration is [`scan_cited_but_undeclared`]'s business — it reports the entry
/// as undeclared rather than guessing its age. (That check shipped as the plan's Task 7;
/// this sentence said "not-yet-shipped" until 2026-09-02, by which point it had been wired
/// into [`call`] for weeks and a reader had proposed rebuilding it.)
///
/// **Gated on `EXPOSURE_THRESHOLD`, not run over every dated entry.** Same `indegree`
/// map computed once per `doctor` run by [`entry_indegree`] and shared with
/// [`scan_conditional_past_due`], so the population is priced consistently.
///
/// **A malformed `**Valid:**` is swallowed here, not reported here** — same split as
/// [`scan_conditional_past_due`]: that is [`scan_validity_unparseable`]'s business;
/// reporting it here too would duplicate the finding.
///
/// **Truncates each section with [`declared_section_text`](crate::librarian::statements::declared_section_text)** before parsing, so a parent
/// entry with no declaration of its own never inherits a nested child's.
///
/// Takes `today_epoch_days` rather than computing `chrono::Utc::now()` itself, so the
/// horizon comparison and the ranking are deterministic under test.
///
/// **The worklist is scoped by [`scope::DoctorScope`]; exposure is not, per Ruling 17.**
/// Same split as [`scan_conditional_past_due`] — a row `scope.admit` refuses drops out of
/// the returned worklist only, never out of the exposure ranking that ordered it. No
/// active project means `DoctorScope` admits everything, so this narrowing is a no-op
/// outside a project checkout.
///
/// Read-only; there is no `fix=`. Reports a worklist, never a verdict — re-running the
/// underlying measurement and judging whether the date is still true is the reader's.
fn scan_dated_stale(
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
    indegree: &std::collections::BTreeMap<(String, String), usize>,
    today_epoch_days: i64,
) -> Result<Vec<Violation>> {
    use crate::librarian::statements::{declared_section_text, parse_validity, Validity};
    // The memoized forms, under their plain names: inside the report's `ExtractMemoScope` a
    // text is extracted once however many scans read it; anywhere else they are the plain calls.
    use crate::librarian::tools::link_scan::extract::entry_sections_memoized as entry_sections;

    let rows = scope.documents(
        conn,
        "SELECT id, abs_path, status FROM artifact ORDER BY abs_path",
        |_| true,
    )?;

    // Named to satisfy `clippy::type_complexity` — the tuple itself is the point: a
    // TOTAL sort key so no two rows can ever compare equal.
    type DatedStaleSortKey = (std::cmp::Reverse<usize>, String, String);
    let mut scored: Vec<(DatedStaleSortKey, Violation)> = Vec::new();
    // Withheld entries already tallied, keyed `(file, entry id)` — see
    // `scan_conditional_past_due` for why the count is deduplicated and the rows are not.
    let mut withheld_seen = std::collections::HashSet::<(String, String)>::new();
    for doc in &rows {
        let (path, status) = (doc.abs_path.clone(), doc.status.clone());
        // An archived row is excluded from the REPORTED population — same guard as
        // `scan_conditional_past_due` and `scan_cited_but_undeclared`; MF-2, 2026-08-20.
        let Some(text) = scope.read_text(&path) else {
            continue;
        };
        if row_is_archived(&path, &status, &text) {
            continue;
        }
        let sections = entry_sections(&text);
        for s in &sections {
            // Keyed by (defining file, token): `F-1` is defined in every session log,
            // so a bare-token lookup would price this entry on other ledgers' traffic.
            let exposure = indegree
                .get(&(path.clone(), s.id.clone()))
                .copied()
                .unwrap_or(0);
            let declared = declared_section_text(s, &sections);
            // A malformed declaration, or a declared class other than `dated`
            // (`invariant`/`conditional`), is not this check's finding — swallow it.
            let Ok(Some(Validity::Dated(iso))) = parse_validity(&declared) else {
                continue;
            };
            let Some(days) = iso_to_epoch_days(&iso) else {
                continue;
            };
            let age = today_epoch_days - days;
            if age < VALIDITY_HORIZON_DAYS {
                continue;
            }
            // Applied last, after the class AND horizon tests, so the withheld count
            // is of entries this check would otherwise have reported — a fresh dated
            // entry is no candidate and is not counted. See
            // `scan_conditional_past_due` for why the count is catalog-wide.
            if exposure < EXPOSURE_THRESHOLD {
                if withheld_seen.insert((path.clone(), s.id.clone())) {
                    scope.note_below_floor_doc("entry_dated_stale", doc);
                }
                continue;
            }
            // Exposure stays global; only the emitted worklist is scoped. See
            // `scan_conditional_past_due` for the full reasoning.
            if !scope.admit_doc("entry_dated_stale", doc) {
                continue;
            }
            scored.push((
                (std::cmp::Reverse(exposure), path.clone(), s.id.clone()),
                doc.violation(
                    "entry_dated_stale",
                    format!(
                        "{} dated {iso} ({age}d old, exposure {exposure}) — re-run the \
                             measurement and record the new figure; this is a worklist, not \
                             a verdict",
                        s.id
                    ),
                ),
            ));
        }
    }
    // The sort key is TOTAL — (Reverse(exposure), path, id) — so no two rows can ever
    // compare equal (an entry id is unique within its own path). Determinism is then a
    // property of the key, not of the sort algorithm's stability: swapping `sort_by`
    // for `sort_unstable_by` here cannot change the output, because there is nothing
    // left for either one to disagree about a tie on. Measured 2026-08-20: a 2-element
    // tie, a 40/300-entry homogeneous-key block, and a 62-entry permutation with one
    // embedded tied pair all failed to expose `sort_unstable_by_key` reordering ties; a
    // 33-entry ledger alternating two exposure values did. Rather than keep hunting for
    // the right fixture shape, the dependency on stability is removed instead.
    scored.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(scored.into_iter().map(|(_, v)| v).collect())
}

/// A Statement other files depend on that declares no decay class at all.
///
/// The inverse of the checks above: they read a declaration, this one reports its
/// absence where absence costs something. These are the de-facto promotions — a
/// Statement genuinely promoted and declared nowhere reads identically here to one
/// nobody got around to declaring; this check cannot and does not distinguish them.
///
/// **It reports "load-bearing and undeclared", never "promoted".** Measured
/// 2026-08-20: a promotion, an eval-fixture list, and a kin reference are
/// syntactically identical — `grep -c '<id>'` counts any mention, and using it as a
/// promotion predicate mislabelled three of five entries in commit `9a982ed5`. That
/// direction stays human; the `detail` string must not contain the word "promoted".
///
/// **Truncates each section with [`declared_section_text`](crate::librarian::statements::declared_section_text)**, never `s.text`, before
/// parsing — same rule as [`scan_conditional_past_due`] and [`scan_dated_stale`]: a
/// parent with no declaration of its own must not inherit a nested child's. For this
/// check specifically, skipping the truncation would fail in the UNSAFE direction: a
/// parent that declares nothing would read the child's declaration as its own and
/// silently stop being reported, even though the parent itself is still undeclared.
///
/// **A malformed `**Valid:**` is swallowed here, not reported here.** Only `Ok(None)`
/// (declares no class at all) is this check's business — a malformed declaration is
/// [`scan_validity_unparseable`]'s finding, and a well-formed declaration of any class
/// means one of the checks above already covers this entry.
///
/// **Gated on `EXPOSURE_THRESHOLD`, using the same shared `indegree`** as
/// [`scan_conditional_past_due`] and [`scan_dated_stale`] — one exposure computation,
/// three consumers, so the population is priced consistently.
///
/// **The worklist is scoped by [`scope::DoctorScope`]; exposure is not, per Ruling 17**
/// — same split as its two siblings above. No active project means `DoctorScope` admits
/// everything, so this narrowing is a no-op outside a project checkout.
///
/// Read-only; there is no `fix=`. Reports a worklist, never a verdict.
fn scan_cited_but_undeclared(
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
    indegree: &std::collections::BTreeMap<(String, String), usize>,
) -> Result<Vec<Violation>> {
    use crate::librarian::statements::{declared_section_text, parse_validity};
    // The memoized forms, under their plain names: inside the report's `ExtractMemoScope` a
    // text is extracted once however many scans read it; anywhere else they are the plain calls.
    use crate::librarian::tools::link_scan::extract::entry_sections_memoized as entry_sections;

    let rows = scope.documents(
        conn,
        "SELECT id, abs_path, status FROM artifact ORDER BY abs_path",
        |_| true,
    )?;

    let mut out = Vec::new();
    for doc in &rows {
        let (path, status) = (doc.abs_path.clone(), doc.status.clone());
        // An archived row is excluded from the REPORTED population — same guard as
        // `scan_conditional_past_due` and `scan_dated_stale`; MF-2, 2026-08-20.
        let Some(text) = scope.read_text(&path) else {
            continue;
        };
        if row_is_archived(&path, &status, &text) {
            continue;
        }
        let sections = entry_sections(&text);
        // One entry id can own more than one `EntrySection` *instance* when the file
        // has duplicate headings (`## A-38` twice) — a distinct anomaly from a genuinely
        // undeclared entry, and `scan_entry_defined_twice`'s finding, not this check's.
        // Without a dedup, every instance pushed its own byte-identical
        // Violation (same id, same shared `indegree` lookup keyed by (path, id) alone,
        // so identical exposure), inflating `by_check` by the instance count rather than
        // the entry count — reproduced live on A-38 (10 rows for one entry). `extract()`'s
        // `seen_defs` binds every citation to the EARLIER heading in file order and
        // discards the rest, so the first instance encountered here (sections are already
        // in heading order) is the one citers actually resolve to; keep that one only.
        let mut seen_ids = std::collections::HashSet::new();
        for s in &sections {
            if !seen_ids.insert(s.id.as_str()) {
                continue;
            }
            // Keyed by (defining file, token): `F-1` is defined in every session log,
            // so a bare-token lookup would price this entry on other ledgers' traffic.
            let exposure = indegree
                .get(&(path.clone(), s.id.clone()))
                .copied()
                .unwrap_or(0);
            let declared = declared_section_text(s, &sections);
            // Only a section that declares NOTHING is this check's business. A
            // malformed declaration (`Err(_)`) is swallowed here too — not this
            // check's finding — and any well-formed declared class means one of the
            // checks above already has this entry covered.
            if !matches!(parse_validity(&declared), Ok(None)) {
                continue;
            }
            // Applied after the class test so the withheld count is of UNDECLARED
            // entries below the floor, not of every entry below it. In a catalog
            // where most entries declare nothing this figure is large, and that is
            // the honest answer to "how much of the undeclared population does this
            // worklist leave out". See `scan_conditional_past_due` for its scope.
            if exposure < EXPOSURE_THRESHOLD {
                scope.note_below_floor_doc("entry_cited_from_outside_but_undeclared", doc);
                continue;
            }
            // Exposure stays global; only the emitted worklist is scoped. See
            // `scan_conditional_past_due` for the full reasoning.
            if !scope.admit_doc("entry_cited_from_outside_but_undeclared", doc) {
                continue;
            }
            out.push(doc.violation(
                "entry_cited_from_outside_but_undeclared",
                format!(
                    "{} is cited {exposure}× from other files and declares no \
                         **Valid:** class — add one of: {}; this is a worklist, not a verdict",
                    s.id,
                    crate::librarian::statements::FORMS
                ),
            ));
        }
    }
    Ok(out)
}

/// A `**Valid:**` line that fails to parse — shape-invalid, calendar-invalid
/// (`dated 2026-02-30`), or an unknown class.
///
/// The fourth partition of the validity-decay family, and the one that closes it.
/// [`scan_conditional_past_due`], [`scan_dated_stale`], and [`scan_cited_but_undeclared`]
/// each deliberately swallow `parse_validity`'s `Err` and defer to this check by name in
/// their own doc comments. Before this check shipped, a malformed declaration was
/// invisible to the whole family: the author tried to declare and failed, and their
/// Statement read as healthy to every check that partitions on class. This closes
/// `docs/issues/archive/2026-08-20-impossible-date-hides-a-statement-from-every-check.md`,
/// whose filed instance (`dated 2026-02-30`) is one shape of this — the other is any
/// value `parse_validity` refuses outright, which the filed bug did not cover.
///
/// **Ungated on exposure, unlike its three siblings.** The exposure gate exists to
/// prioritise DECAY work — is a Statement's claim still true — which presupposes the
/// declaration parsed in the first place. An unparseable declaration is a different
/// failure, a malformed record rather than a stale one, and it costs the author
/// something the moment it is written, regardless of who cites it yet. The population
/// is bounded by how many sections declare `**Valid:**` at all, not by the full corpus —
/// measured 2026-08-20, 1 of 2869 entry sections declares a `**Valid:**` line, so
/// ungated is safe today. If that population grows large enough that this worklist
/// starts burying others the way `entry_cited_from_outside_but_undeclared` buried
/// everything else pre-MF-1, gate it on `EXPOSURE_THRESHOLD` like its siblings.
///
/// **Truncates each section with [`declared_section_text`](crate::librarian::statements::declared_section_text)**, never `s.text` — same
/// rule as the other three: a parent with no declaration of its own must not inherit a
/// nested child's malformed one.
///
/// **The worklist is scoped by [`scope::DoctorScope`], per Ruling 17** — same mechanism
/// as its three siblings, though this check has no exposure metric of its own to keep
/// unscoped (it is ungated, see above). No active project means `DoctorScope` admits
/// everything, so this narrowing is a no-op outside a project checkout. The comment at
/// [`call`]'s fold site that names this function's doc comment for the measured
/// population size refers to the paragraph above, not to this one.
///
/// Read-only; there is no `fix=`. Reports a worklist, never a verdict — the fix is an
/// author correcting the line, not this check guessing what was meant.
fn scan_validity_unparseable(
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
) -> Result<Vec<Violation>> {
    use crate::librarian::statements::{declared_section_text, parse_validity};
    // The memoized forms, under their plain names: inside the report's `ExtractMemoScope` a
    // text is extracted once however many scans read it; anywhere else they are the plain calls.
    use crate::librarian::tools::link_scan::extract::entry_sections_memoized as entry_sections;

    let rows = scope.documents(
        conn,
        "SELECT id, abs_path, status FROM artifact ORDER BY abs_path",
        |_| true,
    )?;

    let mut out = Vec::new();
    for doc in &rows {
        let (path, status) = (doc.abs_path.clone(), doc.status.clone());
        // An archived row is excluded from the REPORTED population — same guard as
        // the other three validity checks; MF-2, 2026-08-20.
        let Some(text) = scope.read_text(&path) else {
            continue;
        };
        if row_is_archived(&path, &status, &text) {
            continue;
        }
        let sections = entry_sections(&text);
        for s in &sections {
            let declared = declared_section_text(s, &sections);
            // This check's whole business is the Err arm the other three swallow.
            let Err(err) = parse_validity(&declared) else {
                continue;
            };
            if !scope.admit_doc("validity_unparseable", doc) {
                continue;
            }
            out.push(doc.violation(
                "validity_unparseable",
                format!(
                    "{} declares a malformed **Valid:** line: {}.{} — this is a worklist, \
                         not a verdict",
                    s.id,
                    err.message,
                    err.hint
                        .as_deref()
                        .map(|h| format!(" {h}"))
                        .unwrap_or_default()
                ),
            ));
        }
    }
    Ok(out)
}

/// Why an `external_prefix` declaration does NOT hold, or `None` when it does: the authority
/// exists under the declaring file's git root and contains at least one `PREFIX-<digits>` id.
///
/// Two bounds, each with its own test, and the second is not implied by the first — a suite
/// rewritten under another id scheme still exists. Id-SHAPED on purpose: a bare substring test
/// for the prefix would accept a file mentioning `"suite": "TC"` and holding no case at all.
/// Falls back to the declaring file's directory only when it is not inside a repo.
pub(crate) fn external_authority_problem(
    door: &crate::librarian::read_door::ReadDoor,
    prefix: &str,
    declaring: &Path,
    authority: &str,
) -> Option<String> {
    let dir = declaring.parent().unwrap_or(Path::new("."));
    let root = crate::librarian::current_project::lookup_git_root(dir)
        .unwrap_or_else(|| dir.to_path_buf());
    // Through the read door: the authority is the declaring file's own text, `root.join` lets an
    // absolute path or a `..` carry it anywhere, and the answer below is a yes/no about the
    // file's content. A refused authority is a finding, never a read.
    let text = match door.text(&root.join(authority)) {
        Ok(t) => t,
        Err(e) if e.is_refusal() => {
            return Some(format!(
                "`{authority}` is not read: it resolves outside the repository or into a \
                 protected location"
            ))
        }
        Err(_) => return Some(format!("`{authority}` does not exist or cannot be read")),
    };
    let id = regex::Regex::new(&format!(r"\b{}-\d+\b", regex::escape(prefix)))
        .expect("an escaped prefix is a valid pattern");
    if id.is_match(&text) {
        None
    } else {
        Some(format!("`{authority}` holds no `{prefix}-<n>` id"))
    }
}

/// `cited_prefix_with_no_definer`: a prefix appears in ≥1 citation but has zero definers
/// — no `## <ID> — <title>` heading anywhere in the corpus, and no artifact declares it via
/// `entry_prefix` either. Neither `link_scan` nor `scan_undefined_entries` reaches this state:
/// both start from an entry a ledger already claims (a heading, a `params` row, a declared
/// namespace), and this prefix owns none of those — it is not a *broken* citation in the
/// resolver's terms, it is not a citation candidate at all, so `link_scan`'s own resolver
/// treats it as prose noise (`resolve.rs`'s `prefix_is_known` gate) and reports nothing.
/// docs/issues/archive/2026-08-26-cited-prefix-with-no-definer-is-invisible.md
///
/// **Threshold, not a bare "any unknown prefix."** Extraction is deliberately dumb — `UTF-8`
/// and `SHA-256` arrive as entry tokens exactly like `T-1` does, and a design doc that quotes
/// `## R-4` in prose is not a namespace either. Firing on every never-defined prefix would
/// make this check indistinguishable from noise; it fires only when the citation VOLUME looks
/// like a real, abandoned-or-never-created namespace rather than an incidental mention.
///
/// **One combined corpus pass**, not three: citations, definitions, and declared prefixes are
/// all read off the same `extract()` call per artifact — the same door
/// [`corpus_cited_tokens`] and [`crate::librarian::catalog::augmentation::body_defined_indices`]
/// use for the citation and definition halves respectively, so this check cannot disagree with
/// either about what counts as one.
///
/// **Ruling 17 applies to both halves, in opposite directions.**
///
/// - **Definers stay corpus-wide, and that is load-bearing rather than ceremonial.** Narrowing
///   `known_prefixes` to the active project would make every prefix defined only in a sibling
///   repo fire here as "no definer anywhere" — including every cross-repo `<repo>:<TOKEN>`
///   citation, which the resolver already, deliberately, declines to turn into an edge. That
///   manufactures false positives out of correct prose: the mirror of the false negatives
///   Ruling 17 names on the exposure side.
/// - **The firing decision is global too; only the REPORT is filtered.** A prefix is a real,
///   unowned namespace or it is not, and that is a property of the corpus rather than of where
///   the reader happens to be standing. What scoping changes is whether they are handed it. A
///   prefix whose in-project citers clear the same two thresholds is reported — listing those
///   citers, and naming the remainder rather than hiding it. One that does not is counted into
///   `scoped_out` and surfaced via `catalog_health.cited_prefix_scoped_by_project`.
///
/// Measured 2026-08-27, before this change: **33 of the check's 47 findings were other repos'
/// rows** — the single largest contributor to a `doctor` report that was 52% foreign after
/// `442d8b7c` had closed the same class for `abs_path_outside_managed_roots`. See
/// `docs/issues/archive/2026-08-27-doctor-still-reports-52pct-foreign-rows-via-six-other-checks.md`.
///
/// A scoped-out prefix is keyed by the group of its first citer **outside** the active project,
/// not by `files[0]`. The alphabetically-first citer overall may well be the in-project one
/// that fell below threshold, and filing the drop under the reader's own project root would
/// read as though their own repo had been excluded from their own report.
///
/// **`cited_prefix_scoped_by_project`'s `n_projects` is a lower bound, not a complete tally.**
/// A scoped-out prefix's foreign citers can span several roots, but only the first (by the same
/// sort as above) is credited to `scoped_out` — one root per finding, not one root per foreign
/// citer. Crediting every foreign root a single prefix touches would let that one prefix inflate
/// `n_projects` past the actual finding count, breaking the hint text's own promise
/// (`{total_scoped} finding(s) across {n_projects} other project root(s)`) that the two numbers
/// describe the same population. Reviewed 2026-09-09.
fn scan_cited_prefix_with_no_definer(
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
) -> Result<Vec<Violation>> {
    use crate::librarian::tools::link_scan::extract::{extract_memoized as extract, CitationKind};

    // Below this, a prefix reads as incidental prose rather than an abandoned namespace —
    // see the bug's own measurement note: not yet swept against the full catalog, so treat
    // as a starting point, not a tuned constant.
    const MIN_CITATIONS: usize = 3;
    const MIN_FILES: usize = 2;
    // DISPERSION ceiling, as a ratio of files to citations, held in integer form to keep the
    // comparison exact: `files * 5 >= cites * 4` is `files / cites >= 0.8`.
    //
    // `MIN_FILES` is a FLOOR on spread — one file is a one-off. This is the CEILING, and the
    // two are not redundant: a prefix cited once per file across many files is an incidental
    // technical term (`UTF-8`, `SHA-256`, `RFC-7396`), where a real ledger namespace clusters,
    // being cited repeatedly by the few documents that actually depend on it.
    //
    // Measured 2026-09-01 over all 14 live findings on this repo: suppresses 6 of 8 noise
    // prefixes and loses ZERO real ones. Two limits, both deliberate and neither a defect:
    //
    //   * the cut is FITTED to that n=14, on one corpus. What the measurement supports is the
    //     DIRECTION of the signal, not this number; a second corpus is what would establish it.
    //   * 6/8 is a structural CEILING rather than a starting point. `GPT-N` (noise) and
    //     `CC-N`/`O-N` (real) sit at exactly 0.50, so no cut on this signal alone separates
    //     them — lowering it to catch `GPT-N` necessarily loses two real prefixes.
    //
    // docs/issues/archive/2026-09-01-citation-volume-gate-selects-for-the-prose-it-excludes.md
    const DISPERSION_NUM: usize = 5;
    const DISPERSION_DEN: usize = 4;

    let corpus = scope.documents(
        conn,
        "SELECT abs_path FROM artifact ORDER BY abs_path",
        |_| true,
    )?;
    let paths: Vec<String> = corpus.iter().map(|d| d.abs_path.clone()).collect();
    // How a detail names a corpus file, and the row a finding is about: `rel_path` on the
    // derived path, the absolute path on the old one (`ScanDoc`).
    let by_path: std::collections::HashMap<&str, &ScanDoc> =
        corpus.iter().map(|d| (d.abs_path.as_str(), d)).collect();
    let shown = |path: &str| {
        by_path
            .get(path)
            .map_or_else(|| path.to_string(), |d| d.shown_path().into_owned())
    };

    let mut known_prefixes: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    // prefix -> (citing path -> count in that file). Corpus-wide: this is the metric.
    let mut citations: std::collections::BTreeMap<
        String,
        std::collections::BTreeMap<String, usize>,
    > = std::collections::BTreeMap::new();
    // The citers inside the active scope — the reported population.
    let mut in_project: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    // prefix -> every (declaring path, authority) claiming it is owned outside the corpus.
    // Corpus-wide for the same reason definers are: ownership is a property of the corpus.
    let mut external: std::collections::BTreeMap<String, Vec<(String, String)>> =
        std::collections::BTreeMap::new();

    for path in &paths {
        let Some(text) = scope.read_text(path) else {
            continue;
        };
        let ex = extract(&text);

        for d in &ex.definitions {
            if let Some((prefix, _)) = d.token.rsplit_once('-') {
                known_prefixes.insert(prefix.to_string());
            }
        }
        known_prefixes.extend(ex.declared_prefixes.iter().cloned());
        // One reader, shared with `refuse_taken_prefixes`, so this check and the uniqueness
        // guard can never disagree about what a file declares.
        let fm = crate::librarian::frontmatter::parse(&text)
            .ok()
            .and_then(|(fm, _)| fm);
        for (prefix, authority) in
            crate::librarian::text::entry_section::declared_external_prefixes(fm.as_ref())
        {
            external
                .entry(prefix)
                .or_default()
                .push((path.clone(), authority));
        }

        // The report's own test for a document (a member the report takes whole counts at
        // `scope=repo`); for a catalog row this is `scope.contains`.
        let reported = by_path
            .get(path.as_str())
            .map_or_else(|| scope.contains(Path::new(path)), |d| scope.reports(d));
        if reported {
            in_project.insert(path.clone());
        }

        for c in &ex.citations {
            let token = match c.kind {
                CitationKind::EntryToken => Some(c.raw.as_str()),
                CitationKind::CrossRepoToken => c.raw.rsplit_once(':').map(|(_, t)| t),
                _ => None,
            };
            let Some(prefix) = token.and_then(|t| t.rsplit_once('-')).map(|(p, _)| p) else {
                continue;
            };
            *citations
                .entry(prefix.to_string())
                .or_default()
                .entry(path.clone())
                .or_insert(0) += 1;
        }
    }

    let mut out = Vec::new();
    for (prefix, by_file) in citations {
        if known_prefixes.contains(&prefix) {
            continue;
        }
        // Declared external: silent while ANY declaration's authority still holds the prefix,
        // otherwise every declaration's reason is carried into the finding below — a stale
        // declaration must not keep muting the check, and must not be reported with the
        // generic remedies either, which are the two that damage an external namespace.
        let broken_declarations: Option<Vec<String>> = match external.get(&prefix) {
            None => None,
            Some(decls) => {
                let verdicts: Vec<Option<String>> = decls
                    .iter()
                    .map(|(declaring, authority)| {
                        external_authority_problem(
                            scope.door(),
                            &prefix,
                            Path::new(declaring),
                            authority,
                        )
                        .map(|why| format!("{} → {why}", shown(declaring)))
                    })
                    .collect();
                if verdicts.iter().any(Option::is_none) {
                    continue;
                }
                Some(verdicts.into_iter().flatten().collect())
            }
        };
        // The METRIC: is this a real, unowned namespace anywhere this catalog can see?
        let total: usize = by_file.values().sum();
        if total < MIN_CITATIONS || by_file.len() < MIN_FILES {
            continue;
        }
        // Scattered roughly one-per-file: an incidental term, not a namespace. Applied to the
        // GLOBAL counts only, because whether a prefix is a real namespace is a property of the
        // corpus rather than of where the reader is standing — the same reasoning the doc
        // comment gives for keeping the firing decision global and filtering only the report.
        if by_file.len() * DISPERSION_NUM >= total * DISPERSION_DEN {
            continue;
        }

        // The WORKLIST: the same two thresholds, re-applied to this project's own citers.
        let mut files: Vec<&String> = by_file
            .keys()
            .filter(|f| in_project.contains(f.as_str()))
            .collect();
        files.sort();
        let scoped_total: usize = by_file
            .iter()
            .filter(|(f, _)| in_project.contains(f.as_str()))
            .map(|(_, n)| *n)
            .sum();

        if scoped_total < MIN_CITATIONS || files.len() < MIN_FILES {
            // At least one citer is necessarily outside the scope here: were they all
            // inside, the scoped counts would equal the global ones and the metric gate
            // above would have let this through.
            let mut outside: Vec<&String> = by_file
                .keys()
                .filter(|f| !in_project.contains(f.as_str()))
                .collect();
            outside.sort();
            // Tally-only call, unlike sites 1-4: this branch is entered because the
            // in-project citers already failed the worklist thresholds above, so there is
            // no `Violation` here for `admit` to gate with a `continue`-on-`false`. Its
            // boolean return is dead by construction at this call site — `first` is drawn
            // from `outside`, i.e. `!in_project.contains(first)`, and `scope.contains`
            // (which `admit` re-tests internally) agrees with `in_project` at `Scope::Project`,
            // so `admit` returns `false` here on every call, never `true`. A future change
            // that lets `admit`/`scope.contains` admit a path `in_project`-excludes must
            // re-derive this site rather than inherit today's "return is always false"
            // (2026-09-09 review, Q1/Important 4/"also fix").
            //
            // **`id`/`abs_path` carry a different KIND of value here than at sites 1-4.**
            // Sites 1-4 pass a row's own artifact id and its own path. This site passes
            // `prefix` — a namespace prefix, not an artifact id, and not this finding's own
            // path — plus `first`, one of the prefix's FOREIGN citers, not the finding's own
            // location (this check's finding has no single path; `files[0]` is the in-project
            // one, deliberately not used for the tally key either — see the doc comment
            // above). A future consumer of `admit`'s `id` parameter must branch on `check`
            // rather than assume every call site carries an artifact-id/own-path pair.
            if let Some(first) = outside.first() {
                scope.admit(
                    Check::CitedPrefixWithNoDefiner.as_str(),
                    prefix.as_str(),
                    first.as_str(),
                );
            }
            continue;
        }

        // Carry the corpus-wide figures into the message rather than dropping them. The
        // reader is being handed a subset and should be able to see that it is one —
        // otherwise scoping trades one silent distortion for another.
        let elsewhere_files = by_file.len() - files.len();
        let elsewhere = if elsewhere_files > 0 {
            format!(
                " A further {} citation(s) across {elsewhere_files} file(s) outside this project \
                 are not listed — the namespace is unowned machine-wide, not only here.",
                total - scoped_total
            )
        } else {
            String::new()
        };

        let citing = files
            .iter()
            .map(|f| shown(f))
            .collect::<Vec<_>>()
            .join(", ");
        let detail = match broken_declarations {
            Some(problems) => format!(
                "`{prefix}-N` is cited {scoped_total} times across {} files and is declared \
                 owned outside the corpus via `external_prefix`, but no declaration holds any \
                 more: {}. The declaration was what kept this check silent, so it no longer \
                 can. Citing files: {citing}.{elsewhere} Repoint `external_prefix` at the file \
                 that now owns these ids, or drop it if the namespace is gone — do NOT add \
                 `## {prefix}-N` headings for an externally-owned namespace, which hands its \
                 allocation to the librarian and turns these citations dangling.",
                files.len(),
                problems.join("; ")
            ),
            None => format!(
                "`{prefix}-N` is cited {scoped_total} times across {} files, but no `## {prefix}-N — \
                 <title>` heading exists anywhere in the corpus and no artifact declares \
                 `entry_prefix: {prefix}`. These citations are neither resolved nor reported \
                 dangling — link_scan's resolver treats a wholly-unknown prefix as prose noise \
                 (the same gate that keeps `UTF-8`/`SHA-256` silent), so this state is reported \
                 nowhere else. Citing files: {citing}.{elsewhere} Either define the namespace (a \
                 heading per entry) or declare it empty via `entry_prefix` if entries are coming \
                 later. If the ids are owned OUTSIDE markdown (a test suite, a JSON fixture, a \
                 code constant), use neither — both damage that state — and declare \
                 `external_prefix: {{{prefix}: <repo-relative path>}}` in an artifact instead; \
                 this check then stays silent only while that file holds a `{prefix}-<n>` id.",
                files.len()
            ),
        };

        out.push(
            by_path[files[0].as_str()].violation_without_id("cited_prefix_with_no_definer", detail),
        );
    }
    Ok(out)
}

/// Every `docs/issues/archive/<name>.md` a document names, ignoring shapes that cannot be a
/// real citation: a placeholder (`<slug>.md`), a glob (`archive/**`), or a run that swallowed
/// a slash or whitespace because the nearest `.md` was somewhere else entirely.
///
/// Deliberately NOT `link_scan::extract` — that reports a `RelPathLink` only for a markdown
/// link (`Event::Start(Tag::Link)`); inline code goes to `scan_tokens`, which reads entry
/// tokens and artifact ids and no paths at all. In this repo the citation form that actually
/// occurs is a backticked path in prose, so extracting via `extract` would have seen none of
/// the four sites that motivated this check.
fn cited_archive_basenames(text: &str) -> std::collections::BTreeSet<String> {
    const NEEDLE: &str = "docs/issues/archive/";
    let mut out = std::collections::BTreeSet::new();
    let mut rest = text;
    while let Some(pos) = rest.find(NEEDLE) {
        let after = &rest[pos + NEEDLE.len()..];
        if let Some(end) = after.find(".md") {
            let name = &after[..end + ".md".len()];
            if !name.contains('/')
                && !name.contains('<')
                && !name.contains('*')
                && !name.contains(char::is_whitespace)
            {
                out.insert(name.to_string());
            }
        }
        rest = after;
    }
    out
}

/// `premature_archive_citation`: a document cites `docs/issues/archive/<slug>.md`, that path
/// holds no artifact, and `docs/issues/<slug>.md` does — the bug is still open and the
/// citation was written at the path the archive flow *would* create.
///
/// **Always wrong by construction, which is the point.** Every other check here needs a
/// threshold or a judgement call to stay quiet; this one needs neither, because there is no
/// world in which the state is correct. The cited path does not exist, and the file it
/// unambiguously means is sitting un-archived one directory up. Both remedies are legitimate
/// — repoint the citation, or complete the archive — and the check prefers neither.
///
/// **Why nothing else reports it.** `audit_doc_refs` does find these as missing paths, but
/// `cap_code_comment` forces High→Med for a source comment, on purpose, so `--fail-on high`
/// stays silent (`severity.rs`). `ArchiveDrop` does not apply either: it keys on whether the
/// *citing* document is archived, not the target. And the citation re-point step
/// (`get_guide("librarian")` § *Archiving / Moving Trackers*) runs only on an archive
/// move, so a citation written
/// before one schedules no repair at all — no event fires, no sweep runs, no procedure owns
/// the fix. See `bug-fix-session-log:F-69` and `claim-decay:DC-2`.
///
/// **Scope is catalogued artifacts only**, so this covers markdown and not `.rs` doc
/// comments. That is the honest half of the boundary: of the four citations that motivated
/// it, this reaches the two in markdown — exactly the two that carried full severity anyway
/// — and the two in this file's own doc comments stay `audit_doc_refs` territory, capped.
///
/// A citer under any `archive/` directory, or a box entry with an `archived:` line, is exempt
/// ([`retired_where_it_lies`]), matching `apply_drops`' `archive_drop`:
/// a retired document citing a path that was correct when written is a record, not drift,
/// and rewriting it would falsify the record to satisfy a linter.
fn scan_premature_archive_citation(
    conn: &rusqlite::Connection,
    scope: &mut scope::DoctorScope,
) -> Result<Vec<Violation>> {
    let corpus = scope.documents(
        conn,
        "SELECT abs_path FROM artifact ORDER BY abs_path",
        |_| true,
    )?;
    let paths: Vec<String> = corpus.iter().map(|d| d.abs_path.clone()).collect();

    // Partition catalogued bug files by basename. Archive is tested FIRST because
    // `/docs/issues/archive/x.md` also contains `/docs/issues/`.
    let mut archived: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    let mut live: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    for p in &paths {
        if let Some((_, tail)) = p.split_once("/docs/issues/archive/") {
            if !tail.contains('/') {
                archived.insert(tail);
            }
        } else if let Some((_, tail)) = p.split_once("/docs/issues/") {
            if !tail.contains('/') {
                live.insert(tail);
            }
        }
    }

    let mut out = Vec::new();
    for doc in &corpus {
        let path = &doc.abs_path;
        let Some(text) = scope.read_text(path) else {
            continue;
        };
        if retired_where_it_lies(path, &text) {
            continue;
        }
        for name in cited_archive_basenames(&text) {
            // The archive path is real — an ordinary, correct citation.
            if archived.contains(name.as_str()) {
                continue;
            }
            // Neither path exists: a plain dead link, and `audit_doc_refs`' to report. Firing
            // here would duplicate it and assert a cause this check cannot know.
            if !live.contains(name.as_str()) {
                continue;
            }
            // 2026-09-09 whole-branch review round 2, C3 (Critical): this whole-function scan
            // used to gate at the top of the OUTER loop, before reading the file or checking
            // whether it cited anything premature — so every catalogued row called `admit()`,
            // and a foreign row that never cites an archive path still tallied into
            // `scoped_out` as though it were a real, suppressed finding. Gated here instead,
            // immediately before the push, so `admit()` fires only for a path that has already
            // been confirmed to carry an actual premature citation. (Round-2 fix: the earlier
            // up-front gate inflated `row_checks_scoped_by_project` for rows with no citation
            // at all.)
            // `id` is passed as `""` — the query above never selects an artifact id, and this
            // check is deliberately NOT on `admits_relevance_exemption`'s allow-list (same
            // reasoning as `backslash_in_git_root`), so the relevance-exemption branch never
            // fires and the id is inert; only `scope.contains(abs_path)` gates this check.
            if !scope.admit_doc("premature_archive_citation", doc) {
                continue;
            }
            out.push(doc.violation_without_id(
                "premature_archive_citation",
                format!(
                    "cites `docs/issues/archive/{name}`, which holds no artifact, while \
                         `docs/issues/{name}` does — the bug is still open and the citation names \
                         the path the archive flow *would* create. The archive sweep is triggered \
                         BY an archive move, so a citation written before one schedules no repair: \
                         no event fires and no procedure owns the fix. Either repoint the citation \
                         to `docs/issues/{name}`, or complete the archive via \
                         `doc(action=\"move\")` and re-point every citation in the same commit."
                ),
            ));
        }
    }
    Ok(out)
}

/// Whether an `unverified:` caveat DECLARES ITSELF DISCHARGED, and is therefore not a
/// finding.
///
/// **Ratifies a convention the corpus invented rather than introducing one.** Measured
/// 2026-09-12 over this check's own population: five records already open their caveat with
/// a marker announcing the doubt's outcome — `CLEARED <date>`, `REFUTED <date>, both by
/// measurement`, `Resolved by measurement, not by a fix from this session`. Five authors
/// reached for the same shape independently, because the field has two machine-readable
/// states (present / absent) and its writers need three: open, settled, never raised.
/// Silencing a settled one previously meant DELETING the sentence recording what was doubted
/// and how it resolved, which is why nobody did it and why the count drifted away from
/// measuring unproven claims.
///
/// **Absence of a marker is unchanged behaviour, and that is the whole design.** This
/// proposal was declined on 2026-08-19 (`CAP-7` open decision 2) because a marker "would
/// leave every caveat written before today unmarked and force them all into whichever bucket
/// the default picks". That cost is paid only if the default moves. It does not: an unmarked
/// caveat is reported exactly as before, so no existing record changes bucket and the change
/// is strictly additive. The premise that reasoning rested on — "no such marker convention
/// exists" — was true when written and is not true now.
///
/// **LEADING and UPPERCASE, both load-bearing.** A marker is a declaration and a declaration
/// goes first — the same reason [`crate::librarian::statements`] anchors `**Valid:**` at
/// column 0 instead of matching its keyword anywhere: prose and field share a vocabulary, so
/// *"resolved the crash by widening the lock"* would otherwise read as a discharge. Caps
/// carry the rest; an uppercase first word is not something ordinary prose produces by
/// accident, and it is what three of the five corpus records already wrote.
///
/// **`MEASURED` is deliberately NOT a marker, and excluding it is the point.** The fifth
/// record opens `MEASURED 2026-09-05 AND WORSE THAN THIS RECORD FIRST STATED` — an
/// ESCALATION wearing the same shape. A rule keyed on *"the caveat was revisited"* rather
/// than *"the doubt was settled"* would silence the one record in the population that got
/// worse, which is the most expensive single mistake available here.
///
/// Silence is monotone under a broken matcher — one that matched everything would empty the
/// check and pass green — so the discrimination is pinned separately by
/// `the_discharge_marker_parser_discriminates`, over a fixture whose answers are known.
fn caveat_is_discharged(caveat: &str) -> bool {
    // `STANDING` is the one marker that settles nothing: the doubt is PERMANENT (no test can
    // observe it, no action is planned), so it is not work, and this check is a worklist.
    // Deliberately a separate word from the four verbs, so a reader of the record can tell a
    // limit that was resolved from one that never can be.
    const MARKERS: [&str; 5] = ["CLEARED", "REFUTED", "RESOLVED", "WITHDRAWN", "STANDING"];
    // The FIRST word only. `split_whitespace` rather than a regex because the rule is
    // POSITIONAL, not shaped: whatever follows the token — a date, a colon, a quoted former
    // value — is the author's prose and none of this function's business.
    let Some(first) = caveat.split_whitespace().next() else {
        return false;
    };
    // Trim non-alphabetic edges so `CLEARED:` and `REFUTED,` count. This cannot smuggle a
    // lowercase token through: trimming never changes case, so `Resolved` stays `Resolved`
    // and does not match.
    let token = first.trim_matches(|c: char| !c.is_ascii_alphabetic());
    MARKERS.contains(&token)
}

/// The home a `TRACKED` caveat routes its residual to: `None` when the caveat is not a
/// `TRACKED` one, `Some(None)` when it is but names no usable artifact id, `Some(Some(id))`
/// for a 16-hex id (quotes and trailing punctuation trimmed).
///
/// **Why a routing rather than a fifth discharge verb.** Most permanent caveats record
/// unshipped WORK — a second half, a guard not built — and silencing them with a marker would
/// delete the only surface still reporting it. `TRACKED` moves the work to an artifact whose
/// own status is queryable, and the scan stays silent only while that home is open: close or
/// archive it (a move re-keys the id, and the dead-artifact-id pre-commit check then forces
/// the citation to follow) and this record reports again.
fn tracked_home(caveat: &str) -> Option<Option<&str>> {
    let mut words = caveat.split_whitespace();
    let first = words
        .next()?
        .trim_matches(|c: char| !c.is_ascii_alphabetic());
    if first != "TRACKED" {
        return None;
    }
    let id = words
        .next()
        .map(|w| w.trim_matches(|c: char| !c.is_ascii_alphanumeric()))
        .filter(|w| w.len() == 16 && w.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
    Some(id)
}

/// The word a `TRACKED` caveat names its home by, whatever its shape: `None` when the caveat is
/// not a `TRACKED` one or names nothing. Trimmed as [`tracked_home`] trims it. On the derived path
/// a word that is not a 16-hex id is tried as a key (ruling P14); the catalog reads ids only.
fn tracked_word(caveat: &str) -> Option<&str> {
    let mut words = caveat.split_whitespace();
    let first = words
        .next()?
        .trim_matches(|c: char| !c.is_ascii_alphabetic());
    if first != "TRACKED" {
        return None;
    }
    words
        .next()
        .map(|w| w.trim_matches(|c: char| !c.is_ascii_alphanumeric()))
        .filter(|w| !w.is_empty())
}

/// `terminal_status_with_caveat`: a bug file whose `status` is terminal *and* whose
/// `unverified:` field is non-empty.
///
/// **This is the reader half of a feature that shipped without one.** The `unverified:`
/// convention landed 2026-08-19 across `CLAUDE.md`, `docs/TAXONOMY.md`,
/// `docs/issues/_TEMPLATE.md` and `src/prompts/guides/tracker-conventions.md`, and authors
/// began using it the same day. Nothing surfaced it: the canonical triage query filters on
/// `status`, and every record carrying a caveat has by definition a terminal one. A caveat
/// nobody can query is the exact defect the field was introduced to fix, so until this check
/// existed the convention only moved the problem from prose into frontmatter.
///
/// Measured 2026-08-19, the population is small and actionable: 8 files carry the field,
/// 7 live and 1 archived.
///
/// **Archived files are included, deliberately.** `docs/issues/archive/` is where terminal
/// records go and nothing re-reads it — so an archived caveat is not less hidden than a live
/// one, it is more. One of the two archived today records that its own fix *widened* another
/// open bug; that is precisely the kind of consequence which must stay reachable after the
/// file stops being read.
///
/// **Reports every caveat, with no severity split** — CAP-7's open decision 2 asked whether
/// to distinguish blocking from informational caveats via a leading marker. Not done, and
/// not deferred silently: no such marker convention exists, so introducing one now would
/// leave every caveat written before today unmarked and force them all into whichever bucket
/// the default picks. That is a worse report than an undifferentiated one. The check is
/// report-only (open decision 1), so the cost of an over-broad list is a line in a scan
/// nobody is gated on.
///
/// **Superseded in part since:** the corpus did grow a marker convention, now read by
/// [`caveat_is_discharged`] (four settled verbs plus `STANDING`), and remaining work can be
/// routed to an open artifact with [`tracked_home`] — silent only while that home is open.
///
/// Reports only; there is no `fix=`. Discharging a caveat means establishing the thing it
/// says was never established, which is work, not repair.
fn scan_terminal_status_with_caveat(
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
) -> Result<Vec<Violation>> {
    // SQL narrows to the rows worth opening; the field itself lives in `extra`, which is
    // NOT catalog-indexed, so the file has to be parsed. Ordered by abs_path for the same
    // reason as every other scan here — a report nobody can diff against a prior run is
    // half a report.
    let rows = scope.documents(
        conn,
        "SELECT id, abs_path, status FROM artifact \
         WHERE kind = 'bug' AND status IN ('fixed', 'mitigated', 'wontfix') \
         ORDER BY abs_path",
        |d| d.kind == "bug" && ["fixed", "mitigated", "wontfix"].contains(&d.status.as_str()),
    )?;

    let mut out = Vec::new();
    for doc in &rows {
        let (abs_path, status) = (&doc.abs_path, &doc.status);
        // Best-effort per file: an unreadable or unparseable bug file is `missing_file`'s
        // finding or nobody's, never a silent caveat.
        // `content` is bound to a local first because `parse` borrows it — the same shape
        // `check_frontmatter_id_matches_catalog` uses, for the same reason.
        let Some(content) = scope.read_text(abs_path) else {
            continue;
        };
        let Ok((Some(fm), _)) = crate::librarian::frontmatter::parse(&content) else {
            continue;
        };
        let Some(raw) = fm.extra.get("unverified") else {
            continue;
        };
        // An empty value is the shape the convention explicitly forbids ("never add it
        // empty, because presence is what a query filters on"). Treat it as absent rather
        // than reporting a caveat with no content.
        let caveat = match raw {
            Value::Null => continue,
            Value::String(s) => s.trim().to_string(),
            other => other.to_string(),
        };
        if caveat.is_empty() {
            continue;
        }

        // A caveat that declares itself discharged is not a finding — see
        // `caveat_is_discharged`. Checked BEFORE `scope.admit` so a settled doubt never
        // enters the worklist, and so the skip is not scoped: a discharged record is
        // discharged in every scope, unlike an admitted one.
        if caveat_is_discharged(&caveat) {
            continue;
        }

        // A routed residual (`tracked_home`): silent while its home is open, reported with its
        // own message once the home is closed, gone, or unnamed. Resolved before `scope.admit`
        // for the same reason as a discharge — an open home silences in every scope.
        //
        // Terminal for a HOME: the bug vocabulary's three plus the lifecycle states a
        // tracker or plan ends in. An archived home has stopped carrying the work.
        const CLOSED: [&str; 6] = [
            "fixed",
            "mitigated",
            "wontfix",
            "archived",
            "done",
            "superseded",
        ];
        let derived = scope.doc_source();
        let lost_home = match tracked_home(&caveat) {
            None => None,
            // Ruling P14, on the derived path: a home named by a word that is not a 16-hex id
            // may be a key, resolved through the derived index (the one document holding it).
            Some(None) => match tracked_word(&caveat).and_then(|key| {
                derived
                    .status_of_key(key, doc.member)
                    .map(|s| (key.to_string(), s.to_string()))
            }) {
                Some((key, s)) if CLOSED.contains(&s.as_str()) => Some(format!(
                    "its residual is `TRACKED` to `{key}`, whose status is `{s}` — the \
                     home closed, so the work lost it"
                )),
                Some(_) => continue,
                None => Some(
                    "its caveat opens with `TRACKED` but names no 16-hex artifact id, so the residual \
                     it routes has no home"
                        .to_string(),
                ),
            },
            Some(Some(home)) => {
                // Ruling P14: a 16-hex id is an old id by definition. On the derived path it
                // resolves first to the document with that old id (`OldIds`) in the record's own
                // checkout (`doc.member`; in a worktree session both copies of a document have one
                // old id), then in another member, and failing that through the old catalog by
                // id, which is all the catalog asks (a home in another checkout, or a row whose
                // id is not its path's). Found by neither, the home is gone on both paths.
                // A home found among the derived documents is named by its key too, beside the
                // hex the caveat holds (the catalog names it by the hex alone).
                let mut home_key = String::new();
                let home_status: Option<Option<String>> = match derived
                    .doc_of_old_id(home, doc.member)
                {
                    Some((s, key)) => {
                        if let Some(key) = key {
                            home_key = format!(" (`{key}`)");
                        }
                        Some(Some(s.to_string()))
                    }
                    None => {
                        // A home whose old row lies under a checkout that has not opted in is
                        // read from nothing (E7e-1): no finding about that home.
                        let row: Option<(String, Option<String>)> = conn
                            .query_row(
                                "SELECT abs_path, status FROM artifact WHERE id = ?1",
                                [home],
                                |r| Ok((r.get(0)?, r.get(1)?)),
                            )
                            .optional()?;
                        match row {
                            Some((abs_path, _)) if scope.serves_nothing(&abs_path) => continue,
                            row => row.map(|(_, status)| status),
                        }
                    }
                };
                match home_status {
                    None => Some(format!(
                        "its residual is `TRACKED` to `{home}`, which resolves to no artifact — \
                         the home was moved or deleted, so the work lost it"
                    )),
                    Some(Some(s)) if CLOSED.contains(&s.as_str()) => Some(format!(
                        "its residual is `TRACKED` to `{home}`{home_key}, whose status is `{s}` — \
                         the home closed, so the work lost it"
                    )),
                    _ => continue,
                }
            }
        };

        if !scope.admit_doc("terminal_status_with_caveat", doc) {
            continue;
        }

        // Char-wise, not byte-wise: these are prose and routinely contain non-ASCII.
        // cap-class: RESULT_CAP doctor.caveat_chars — probed
        const CAVEAT_MAX: usize = 240;
        let shown = if caveat.chars().count() > CAVEAT_MAX {
            format!("{}…", caveat.chars().take(CAVEAT_MAX).collect::<String>())
        } else {
            caveat
        };

        out.push(doc.violation(
            "terminal_status_with_caveat",
            match lost_home {
                Some(problem) => format!(
                    "status is `{status}` (terminal) and {problem}. Re-home it — `TRACKED \
                     <id>` of an OPEN artifact carrying the work — or, if the work is done or \
                     can never be, discharge the caveat with a leading CLEARED / REFUTED / \
                     RESOLVED / WITHDRAWN, or STANDING. See the repo's bug template \
                     (codescout: docs/issues/_TEMPLATE.md)."
                ),
                None => format!(
                    "status is `{status}` (terminal) but `unverified:` is set, so the canonical \
                     triage query — kind=\"bug\" with status in open/taken/investigating — cannot \
                     reach this record. The caveat says: \"{shown}\". Either discharge it and \
                     clear the field, or leave both: the record stays honest AND findable, which \
                     is the whole point of the field. Remaining WORK can be routed with a leading \
                     `TRACKED <id>` of an open artifact carrying it; a limit no action can settle \
                     takes a leading STANDING. See the repo's bug template (codescout: \
                     docs/issues/_TEMPLATE.md)."
                ),
            },
        ));
    }
    Ok(out)
}

/// What an artifact's `expects_augmentation:` frontmatter value says, and its parse: they live
/// beside the sidecar they name (`augmentation_sidecar`), and the doctor checks read them here.
pub(crate) use crate::librarian::augmentation_sidecar::{parse_declaration, Declaration};

/// `augmentation_declared_but_absent`: frontmatter declares `expects_augmentation: true`
/// and this catalog holds no augmentation row for the artifact.
///
/// **Augmentation is the one artifact state with no on-disk form.** Rows, frontmatter and
/// body all rebuild from disk; `prompt`, `params`, `params_schema`
/// and `entry_collection` live only in the catalog, which is
/// machine-local and git-ignored. So the absence is invisible by construction: no `reindex`
/// attaches or restores the row, so a loss is repaired by nothing and reported by nothing
/// else; `doc(get)` returns `augmentation: null`
/// without comment; and the documented `append_entry` / `update_entry` / `entry_filter`
/// calls fail only at use, one caller at a time.
///
/// **Why a declaration rather than a heuristic.** The obvious detector is to read the body
/// for a `[LIVE]` claim. Measured 2026-08-26 across 4,195 catalogued artifacts: 29 mention
/// `[LIVE]` outside fenced code, and 23 of those carry no augmentation — essentially all of
/// them guides, specs, plans and bug files *describing the mechanism*, including this
/// check's own bug file. A body-sniffing gate is 23 false positives and one true one. The
/// intent simply is not recoverable from prose, so it has to be stated.
///
/// This is the same remedy `entry_prefix` uses, for the same reason and in the same place:
/// *"Frontmatter, because the catalog is machine-local and git-ignored. A declaration
/// stored in the augmentation is absent in a fresh clone."* A ledger is declared, never
/// inferred; so is an augmentation. Firing in a fresh clone is correct behaviour, not a
/// false positive — that clone genuinely has no augmentation, and this check is how its
/// owner finds out before an `append_entry` does.
///
/// Reports only; there is no `fix=`. Re-attaching means supplying a prompt, and often a
/// schema and a template — authored content, not repair. The check names what is missing;
/// it cannot know what it said.
/// docs/issues/archive/2026-08-23-research-index-tracker-has-no-augmentation.md
fn scan_augmentation_declared_but_absent(
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
) -> Result<Vec<Violation>> {
    // The LEFT JOIN is the cost control: only artifacts that could violate are opened, so
    // an already-augmented artifact is never read from disk. Ordered by abs_path like every
    // other scan here — a report nobody can diff against a prior run is half a report.
    let mut stmt = conn.prepare(
        "SELECT a.id, a.abs_path FROM artifact a \
         LEFT JOIN artifact_augmentation g ON g.artifact_id = a.id \
         WHERE g.artifact_id IS NULL AND a.missing_since IS NULL \
         ORDER BY a.abs_path",
    )?;
    let rows: Vec<(String, String)> = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<_>>()?;

    let mut out = Vec::new();
    for (id, abs_path) in &rows {
        // Best-effort per file, as in `scan_terminal_status_with_caveat`: an unreadable or
        // unparseable artifact is `missing_file`'s finding or nobody's, never a silent
        // declaration. `content` is bound first because `parse` borrows it.
        let Some(content) = scope.read_text(abs_path) else {
            continue;
        };
        let Ok((Some(fm), _)) = crate::librarian::frontmatter::parse(&content) else {
            continue;
        };
        let Some(raw) = fm.extra.get("expects_augmentation") else {
            continue;
        };

        let sidecar_rel = match parse_declaration(raw) {
            Declaration::Absent => continue,
            Declaration::Unparseable => {
                if !scope.admit("augmentation_declaration_unparseable", id, abs_path) {
                    continue;
                }
                out.push(Violation::new(
                    "augmentation_declaration_unparseable",
                    Some(id.clone()),
                    abs_path.clone(),
                    format!(
                        "`expects_augmentation: {raw}` is neither a boolean nor a sidecar \
                         path ending .yaml/.yml, so it declares nothing. Its author almost \
                         certainly believes this artifact is covered and it is not — the \
                         same failure `validity_unparseable` exists to catch. Write \
                         `true`, or the repo-relative path of the sidecar holding its shape."
                    ),
                ));
                continue;
            }
            Declaration::Declared { sidecar } => sidecar,
        };

        // Gated here, before `detail`'s multi-branch format!(), rather than at the
        // out.push() below: skip formatting work on a scoped-out row, and match the other
        // eight row-grain sites. One scan whose two outputs (this one and
        // `augmentation_declaration_unparseable` above) scope differently is a trap for the
        // next reader who assumes gating one gates both — gate each explicitly.
        if !scope.admit("augmentation_declared_but_absent", id, abs_path) {
            continue;
        }

        // A declared sidecar that EXISTS on disk is a different finding from one that does
        // not: the first is read by writes and `get` from the committed file, the second needs
        // a machine that still holds the row. Reporting both under one detail would hide that.
        //
        // A third state: the declared path is REFUSED (it leaves the repository, lexically or
        // through a link). No reindex attaches it, so "Run reindex" would be wrong advice, and
        // `root.join(rel).is_file()` followed the link and called an outside file "present".
        let refusal: Option<String> = sidecar_rel.as_deref().and_then(|rel| {
            let root =
                crate::librarian::current_project::lookup_git_root(std::path::Path::new(abs_path))?;
            crate::librarian::augmentation_sidecar::confined_path(&root, rel, "attach")
                .err()
                .map(|e| format!("{e:#}"))
        });
        let recoverable = sidecar_rel.as_deref().is_some_and(|rel| {
            crate::librarian::current_project::lookup_git_root(std::path::Path::new(abs_path))
                .map(|root| root.join(rel).is_file())
                .unwrap_or(false)
        });

        let detail = if let Some(why) = refusal {
            let rel = sidecar_rel.unwrap_or_default();
            format!(
                "frontmatter declares `expects_augmentation: {rel}`, but that path is refused: \
                 {why}. Nothing will attach it, so `reindex` is not the remedy. Declare a \
                 repo-relative sidecar that stays inside the repository."
            )
        } else if recoverable {
            let rel = sidecar_rel.unwrap_or_default();
            format!(
                "frontmatter declares `expects_augmentation: {rel}` and that sidecar is \
                 present, but this catalog holds no augmentation row for it. Writes and \
                 `get` read the committed sidecar. `find(augmented=...)`, a `find` item's \
                 `entry_collection` and `tracker_design` read only this row, so the document \
                 is missing there. No `reindex` attaches one. `params` are \
                 deliberately not carried, so a tracker cloned from the repository starts \
                 with no rows."
            )
        } else {
            let named = match sidecar_rel.as_deref() {
                Some(rel) => format!(
                    "declares `expects_augmentation: {rel}`, but no such sidecar exists on \
                     disk"
                ),
                None => "declares `expects_augmentation: true`, which records that a shape \
                         is expected but not what it was"
                    .to_string(),
            };
            format!(
                "frontmatter {named}, and this catalog holds no augmentation for it. Its \
                 prompt, params_schema and entry_collection are all absent: it contributes no \
                 [LIVE] block to librarian(action=\"context\"). With no sidecar there is \
                 nothing on disk to rebuild from, so `reindex` cannot help and reports \
                 healthy regardless. The shape survives only in the catalog of a machine \
                 that has not lost it — run librarian(action=\"doctor\", \
                 fix=\"export_augmentations\") THERE and commit the result. Failing that, \
                 author the sidecar file the frontmatter declares (`prompt`, `params_schema`, …) \
                 and commit it; `doc(action=\"augment\")` is refused."
            )
        };

        out.push(Violation::new(
            "augmentation_declared_but_absent",
            Some(id.clone()),
            abs_path.clone(),
            detail,
        ));
    }
    Ok(out)
}

/// `sidecar_shape_drift`: the artifact HAS an augmentation row, declares a sidecar, that
/// sidecar exists on disk — and the two disagree about the shape.
///
/// **This is the safety net for `doc(action="augment")`'s write-through, and it is why that
/// write-through is trustworthy.** Write-through can only ever cover the call sites someone
/// remembered to sweep; this check covers the invariant regardless of how the disagreement
/// arose — a hand-edit, a graft, a worktree merge, a future writer nobody swept. The failure
/// it guards is one this mechanism has already produced once: the export skips an artifact
/// whose sidecar exists, `reindex` attaches only when a row is absent, so before the
/// write-through landed nothing could update a committed sidecar, and a fresh clone restored
/// the superseded shape reporting `augmentations_restored: 1` — success. A stale sidecar is
/// worse than an absent one, because absence is loud and staleness restores clean.
///
/// **Reports only, and deliberately has no `fix=` — because drift has a DIRECTION this check
/// cannot determine.** If the catalog is newer (a local shape change not yet exported),
/// re-exporting is right. If the *sidecar* is newer — someone pulled a teammate's shape change
/// and has not reindexed, so the local row is the stale one — re-exporting destroys the
/// committed shape and replaces it with the stale local row, which is the very data loss this
/// family of checks exists to prevent. mtime cannot discriminate: a git checkout stamps the
/// file with checkout time regardless of semantic age, so the newer-looking file is routinely
/// the older shape. The remedy therefore requires a human judgement about which side is right,
/// exactly as `augmentation_declared_but_absent` concluded for its own case.
///
/// **The first live run replaced that argument with a stronger one, and this is the argument
/// the design now rests on.** The very first finding — `docs/trackers/open-issue-work-queue.md`
/// — drifted in BOTH DIRECTIONS AT ONCE: the sidecar held a `prompt` edit the catalog never
/// received (a hand-edit of the committed YAML never touches the catalog), while the catalog
/// held a newer `params_schema`. So direction is not a property of an ARTIFACT at all; it is a
/// property of each FIELD. A per-artifact `fix=` is therefore not merely risky, it is
/// **incoherent** — there is no single direction for it to point, and either choice destroys
/// real content: re-exporting would have deleted the widened-vocabulary documentation, and
/// applying the sidecar would have deleted the refined schema description. Getting this from
/// the FIRST live finding means the field-level case is not rare, so a repair shipped on the
/// caution argument would have destroyed one field or the other on its first use.
///
/// Do not "fix" this by adding a `fix=`. If a future reader wants one, the smallest sound
/// version is per-field and requires the operator to choose a side per field, which is the
/// human judgement above with extra machinery, not a replacement for it.
///
/// A sidecar that exists but does not parse is reported separately as `sidecar_unparseable`,
/// because **nothing else can see it**: `reindex` skips the artifact entirely once a row is
/// present, so a corrupt committed shape would otherwise sit unread until the machine that
/// holds the row loses it — which is the one moment it is needed and the one moment it fails.
fn scan_sidecar_shape_drift(
    conn: &rusqlite::Connection,
    scope: &mut scope::DoctorScope,
) -> Result<Vec<Violation>> {
    use crate::librarian::augmentation_sidecar as sidecar;

    // The inverse JOIN of the sibling check: only AUGMENTED artifacts can drift, so an
    // unaugmented one is never opened. Ordered by abs_path so two runs can be diffed.
    let mut stmt = conn.prepare(
        "SELECT a.id, a.abs_path FROM artifact a \
             JOIN artifact_augmentation g ON g.artifact_id = a.id \
             WHERE a.missing_since IS NULL \
             ORDER BY a.abs_path",
    )?;
    let rows: Vec<(String, String)> = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<_>>()?;

    let mut out = Vec::new();
    for (id, abs_path) in &rows {
        // 2026-09-09 whole-branch review round 2, C3 (Critical): this whole-function scan
        // took no `DoctorScope` and pushed both findings below unconditionally, so a foreign
        // repo's own sidecar drift — visible only because it shares this catalog — surfaced
        // in every scope. `admit()` is called at EACH of the two push sites below, on the
        // row's real id, rather than once at the top of the loop — a row that turns out to
        // have no declared sidecar, an absent one, or no drift never calls `admit()` at all,
        // so it never inflates `scoped_out` with a tally for a violation that was never going
        // to fire. (Round-2 fix: the up-front gate this comment used to describe called
        // `admit()` for every augmented row regardless of outcome, so a foreign row with no
        // drift still tallied into `row_checks_scoped_by_project` under
        // `sidecar_shape_drift`. Both findings still share one check name in the `admit()` call —
        // `sidecar_shape_drift` — because both are about the same (id, abs_path) pair. Both
        // `SidecarShapeDrift` and `SidecarUnparseable` ARE on `admits_relevance_exemption`'s
        // allow-list, but only `sidecar_shape_drift`'s membership is ever read here — the
        // literal name passed to `admit()` never varies, so `SidecarUnparseable`'s own
        // membership on that list is inert (see its doc comment there). One consequence of
        // the shared literal name: a scoped-out `sidecar_unparseable` row tallies under
        // `sidecar_shape_drift` in `scope.scoped_out()`, not under its own name — today both
        // findings fold into the same per-root `sidecar_shape_drift` aggregate in the
        // published report either way, so no published number differs, but `scoped_out`'s
        // keyed-by-check design should not be credited with distinguishing the two here.
        let Some(content) = scope.read_text(abs_path) else {
            continue;
        };
        let Ok((Some(fm), _)) = crate::librarian::frontmatter::parse(&content) else {
            continue;
        };
        let Some(raw) = fm.extra.get("expects_augmentation") else {
            continue;
        };
        // `true` declares no sidecar and an unparseable value is the sibling check's finding.
        let Declaration::Declared { sidecar: Some(rel) } = parse_declaration(raw) else {
            continue;
        };
        let Some(root) =
            crate::librarian::current_project::lookup_git_root(std::path::Path::new(abs_path))
        else {
            continue;
        };
        let path = root.join(&rel);
        // Declared-but-absent with a row present is not this check's case and is not silent:
        // the artifact simply has no committed shape yet, which the export exists to fix.
        if !path.is_file() {
            continue;
        }

        let committed = match sidecar::read_in(&root, &rel) {
            Ok(s) => s,
            Err(e) => {
                if !scope.admit("sidecar_shape_drift", id, abs_path) {
                    continue;
                }
                out.push(Violation::new(
                    "sidecar_unparseable",
                    Some(id.clone()),
                    abs_path.clone(),
                    if e.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
                        .is_some()
                    {
                        // A REFUSAL (the declared path leaves the repository), not a parse failure:
                        // "repair the YAML / delete it" would point at a file outside the repo.
                        format!(
                            "the declared sidecar `{rel}` is refused: {e:#}. It was not opened. \
                             Declare a repo-relative sidecar that stays inside the repository; do \
                             not edit or delete the file behind the link."
                        )
                    } else {
                        format!(
                        "`{rel}` is declared and present but does not parse: {e:#}. On a checkout \
                             that has opted in, the derived reindex records it as \
                             `sidecar_invalid` and serves the document without augmentation; \
                             elsewhere nothing reads it, so a \
                             corrupt committed shape stays unread until the machine holding the row \
                             loses it, which is the one moment it is needed. Repair the YAML by hand, \
                             or delete it and re-run librarian(action=\"doctor\", \
                             fix=\"export_augmentations\") on a machine whose row is correct."
                        )
                    },
                ));
                continue;
            }
        };

        let Ok(Some(row)) = crate::librarian::catalog::augmentation::get_by_conn(conn, id) else {
            continue;
        };
        let fields = sidecar::drifting_fields(&row, &committed);
        if fields.is_empty() {
            continue;
        }
        if !scope.admit("sidecar_shape_drift", id, abs_path) {
            continue;
        }

        out.push(Violation::new(
            "sidecar_shape_drift",
            Some(id.clone()),
            abs_path.clone(),
            format!(
                "the committed sidecar `{rel}` and this catalog's augmentation disagree on: {}. \
                     One of them is stale and THIS CHECK CANNOT TELL WHICH — mtime does not \
                     discriminate, because a git checkout stamps the file with checkout time \
                     whatever its shape's age. Read the difference before acting. If your catalog is \
                     right (you changed the shape here and it has not been published), DELETE the \
                     sidecar and then re-run librarian(action=\"doctor\", \
                     fix=\"export_augmentations\") — that fix CREATES sidecars and never refreshes \
                     them, so it skips any artifact whose sidecar already exists, which is every \
                     finding this check can emit. Without the delete it reports exported: 0, exits \
                     successfully, and repairs nothing. If the SIDECAR is \
                     right (you pulled someone else's shape change), do NOT export — that would \
                     overwrite their shape with your stale row; leave the sidecar as it is, which \
                     is the shape a fresh clone restores. Until this is resolved, a fresh clone restores whatever the \
                     sidecar says and reports success.",
                fields.join(", ")
            ),
        ));
    }
    Ok(out)
}

/// Every structured fix pointer a bug file's `## Fix provenance` section carries.
///
/// Returns one `(sha, patch_id)` per `- **SHA:**` line, each paired with the
/// `- **patch-id:**` line that follows it before the next SHA. Empty when the file declares
/// none. Deliberately NOT a general hex sweep — see [`scan_archived_fix_sha_unresolvable`]
/// for why that would be worse than useless.
///
/// A value is read in backticks, or bare as the first token when that token is hex of at least
/// seven characters (`f897457de (experiments)`), the form the bugs readme template shows.
///
/// **Plural, because a fix is not always one commit, and the singular shape hid one.**
/// `docs/issues/archive/2026-08-19-entry-without-definition-…` is fixed by two commits in
/// two files, neither superseding the other. Written against a parser that could hold one
/// pair, its author reached for a table instead — which read well to a human and was
/// invisible here, so both anchors it recorded were verified by nothing. A shape that makes
/// the honest case unrepresentable gets worked around, and the workaround is the defect.
fn structured_fix_pointers(content: &str) -> Vec<(String, Option<String>)> {
    fn backticked(s: &str) -> Option<String> {
        let start = s.find('`')? + 1;
        let rest = s.get(start..)?;
        let end = rest.find('`')?;
        Some(rest[..end].to_string())
    }
    // A value is a leading backticked token, or else a bare leading token that is hex of 7+
    // chars, optionally behind a `<repo>:` prefix (a sibling-repo citation). Prose such as
    // `none` or `n/a` is no pointer, and neither is a code span that merely follows prose.
    fn pointer_value(s: &str) -> Option<String> {
        let t = s.trim_start();
        if t.starts_with('`') {
            return backticked(t);
        }
        let tok = t.split_whitespace().next()?;
        let hex = match tok.split_once(':') {
            Some((repo, hex))
                if !repo.is_empty()
                    && repo
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') =>
            {
                hex
            }
            Some(_) => return None,
            None => tok,
        };
        (hex.len() >= 7 && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| tok.to_string())
    }
    let mut out: Vec<(String, Option<String>)> = Vec::new();
    // Fenced lines are quotations, not declarations. A bug file that shows a provenance
    // block — to teach the shape, or to reproduce a defect in this very parser — had its
    // example read as its own claim, and the SHA inside it verified as though declared.
    // Same treatment `tracker-conventions` gives `**Valid:**` / `**Rests on:**`, and the
    // same hazard already documented on `corpus_cited_tokens`. Measured before shipping:
    // of 75 declared pointer lines in docs/issues/, 74 sit outside fences and the only
    // fenced one is a worked example, so this loses no real declaration.
    // docs/issues/archive/2026-08-26-structured-fix-pointers-reads-a-fenced-example-as-a-declaration.md
    let mut fence = crate::util::markdown_fence::FenceState::new();
    for line in content.lines() {
        let t = line.trim_start();
        if fence.feed(t) {
            continue;
        }
        if fence.in_fence() {
            continue;
        }
        if let Some(rest) = t.strip_prefix("- **SHA:**") {
            if let Some(sha) = pointer_value(rest) {
                out.push((sha, None));
            }
            continue;
        }
        if let Some(rest) = t.strip_prefix("- **patch-id:**") {
            // Attach to the most recent SHA still missing one. A patch-id line appearing
            // before any SHA line anchors nothing this check can verify, so it is dropped
            // rather than guessed onto a later commit it may not describe.
            if let Some(last) = out.last_mut() {
                if last.1.is_none() {
                    last.1 = pointer_value(rest);
                }
            }
        }
    }
    out
}
/// Whether the file carries a `Fix provenance` heading at all, outside any fence.
///
/// **This exists because [`structured_fix_pointers`] never looks at headings.** It sweeps the
/// whole file for two bullet forms, so "no section was written" and "the section was written
/// and nothing in it parses" are different states that produced one identical sentence —
/// *"no `## Fix provenance` pointer is declared"* — and the second reads as a flat
/// contradiction to an author looking straight at the section.
/// docs/issues/archive/2026-09-13-fix-anchor-check-reports-absent-when-it-means-unparseable.md
///
/// Any heading LEVEL counts. Level is irrelevant to whether the pointers parse, so refusing a
/// `### Fix provenance` here would send its author to fix the one thing that was never the
/// problem. Fenced lines are skipped for [`structured_fix_pointers`]'s reason: a worked example
/// quoting the section is a quotation, not a declaration.
fn declares_fix_provenance_heading(content: &str) -> bool {
    let mut fence = crate::util::markdown_fence::FenceState::new();
    for line in content.lines() {
        let t = line.trim_start();
        if fence.feed(t) {
            continue;
        }
        if fence.in_fence() {
            continue;
        }
        let Some(rest) = t.strip_prefix('#') else {
            continue;
        };
        if rest
            .trim_start_matches('#')
            .trim()
            .eq_ignore_ascii_case("fix provenance")
        {
            return true;
        }
    }
    false
}

/// Whether a bug record says where its fix came from: a parseable `## Fix provenance` pointer
/// ([`structured_fix_pointers`]), or a non-empty `no_fix_commit:` stating that nothing was
/// committed. An empty `no_fix_commit` counts as absent, like `unverified:`: presence is what a
/// reader queries.
///
/// **The predicate that separates "owes an anchor" from "owes the rest of one".**
/// `terminal_status_without_fix_anchor` fires when this is false; when it is true but
/// [`declares_fix_pair`] is false the record is reported as `fix_anchor_missing_patch_id`
/// instead. The archive guards in `update` and `move` ([`refuse_unanchored_archive`]) share both
/// predicates, because the guards exist as the check stops looking at exactly the transition its
/// rule is for, so the two must agree on what "anchored" means: a second copy of this logic
/// would let a record pass one and fail the other.
pub(crate) fn declares_fix_anchor(content: &str) -> bool {
    !structured_fix_pointers(content).is_empty() || declares_no_fix_commit(content)
}

/// Whether the frontmatter carries a non-empty `no_fix_commit:` — the author's statement that
/// nothing was committed, so no anchor can exist. Empty counts as absent, like `unverified:`.
fn declares_no_fix_commit(content: &str) -> bool {
    let Ok((Some(fm), _)) = crate::librarian::frontmatter::parse(content) else {
        return false;
    };
    match fm.extra.get("no_fix_commit") {
        None | Some(Value::Null) => false,
        Some(Value::String(s)) => !s.trim().is_empty(),
        Some(other) => !other.to_string().is_empty(),
    }
}

/// Whether a bug record's fix anchor is **recoverable after a rebase**: at least one
/// `## Fix provenance` pointer carries a non-empty patch-id ([`structured_fix_pointers`]), or a
/// non-empty `no_fix_commit:` says nothing was committed.
///
/// **The question [`declares_fix_anchor`] does not ask.** That predicate answers *"did the author
/// write anything shaped like a pointer?"*; a lone `- **SHA:**` bullet satisfies it, though the
/// SHA is the half that dies when `experiments` is rebased and the patch-id — a content hash of
/// the diff — is the half that survives. A record with only the SHA reads as anchored until the
/// next rebase, at which point `archived_fix_sha_unresolvable` finds the SHA dead and the
/// patch-id that would have recovered it was never required.
/// docs/issues/archive/2026-09-20-the-fix-anchor-check-accepts-a-sha-with-no-patch-id.md
///
/// **Both parser and `declares_fix_anchor` stay as they were**: [`structured_fix_pointers`]
/// returns the patch-id as an `Option` deliberately, and it has two other consumers whose
/// inverse property depends on that. The strictness lives here, in the one caller that owes the
/// recoverability question. An EMPTY backticked patch-id (`` ` ` ``) counts as absent: presence
/// of a value is what recovers anything.
pub(crate) fn declares_fix_pair(content: &str) -> bool {
    structured_fix_pointers(content)
        .iter()
        .any(|(_, patch_id)| patch_id.as_deref().is_some_and(|p| !p.trim().is_empty()))
        || declares_no_fix_commit(content)
}

/// Which half of the recoverable fix pair a `fixed`/`mitigated` bug still owes. `Nothing` means it
/// declares no anchor at all; `PatchId` means it declares a SHA but no patch-id (the half that
/// survives a rebase). Shared by [`refuse_unanchored_archive`] and [`closing_advisory`], so the
/// guard, the advisory and the doctor checks cannot disagree on what "anchored" means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FixAnchorGap {
    Nothing,
    PatchId,
}

/// `None` iff the content declares the recoverable pair ([`declares_fix_pair`]).
pub(crate) fn fix_anchor_gap(content: &str) -> Option<FixAnchorGap> {
    if declares_fix_pair(content) {
        None
    } else if declares_fix_anchor(content) {
        Some(FixAnchorGap::PatchId)
    } else {
        Some(FixAnchorGap::Nothing)
    }
}

/// Where the fix anchor is explained. It is the repo's bug template, not a shipped guide: the
/// bug-file procedure is one repo's pattern (until 2026-11-11 `tracker-conventions` held it).
/// A test pins the template to the tokens this check enforces, so the pointer cannot outlive
/// the explanation.
pub(crate) const CLOSING_SECTION: &str =
    "the repo's bug template (codescout: docs/issues/_TEMPLATE.md)";

/// What to add so the record declares the pair. The archive-only clauses ("archive in the same
/// call", "Then archive.") are NOT here: [`refuse_unanchored_archive`] appends them.
fn fix_anchor_remedy(gap: FixAnchorGap) -> &'static str {
    match gap {
        FixAnchorGap::Nothing => {
            "Add a `## Fix provenance` section with two bullets, `- **SHA:** `<sha>` (`experiments`)` \
             and `- **patch-id:** `<id>`` from `git show <sha> | git patch-id --stable`, via \
             doc(action=\"update\", patch={body_edits: [...]}). If nothing was committed, declare \
             `no_fix_commit: \"<reason>\"` via patch.extra instead."
        }
        FixAnchorGap::PatchId => {
            "Add the patch-id as its own bullet under the SHA, `- **patch-id:** `<id>``, with the \
             id from `git show <sha> | git patch-id --stable` (docs/RELEASE.md § Citing a fix), \
             via doc(action=\"update\", patch={body_edits: [...]}). Both labels must be line-start \
             bullets outside any fence: a patch-id written on the SAME line as the SHA is not \
             parsed. If nothing was committed, declare `no_fix_commit: \"<reason>\"` via \
             patch.extra instead."
        }
    }
}

/// The advisory `doc(action="update")` returns when THIS call sets a bug to `fixed` or
/// `mitigated` and `content` (the file as it will be written) lacks the recoverable pair.
///
/// It informs and never refuses: the operator chose "learn the rule and decide" over a refusal on
/// 2026-11-03. Measured that day: 95 of 165 `fixed`/`mitigated` closings since 2026-10-17 carried
/// no anchor, and every archived bug carried one because the archive guard refuses the rest.
/// docs/boxes/quality/bugs/2026-11-22-tracker-conventions-sections-that-a-write-needs-are-declared.md
pub(crate) fn closing_advisory(
    kind: &str,
    abs_path: &Path,
    new_status: &str,
    content: &str,
) -> Option<String> {
    if !is_bug_record(kind, content) || !matches!(new_status, "fixed" | "mitigated") {
        return None;
    }
    let gap = fix_anchor_gap(content)?;
    let headline = match gap {
        FixAnchorGap::Nothing => format!(
            "This `{new_status}` bug declares no fix anchor. Archiving it will be refused until it does."
        ),
        FixAnchorGap::PatchId => format!(
            "This `{new_status}` bug declares a fix SHA but no patch-id, and a SHA alone orphans on \
             the next rebase. Archiving it will be refused until it does."
        ),
    };
    // A `kind: bug` file points at the repository's template; a box entry points at the readme of
    // its box, because a repository that makes the box from the built-in template has no such file.
    let pointer = if kind == "bug" {
        CLOSING_SECTION.to_string()
    } else {
        box_readme_pointer(abs_path)
    };
    Some(format!(
        "{headline} {} See {pointer}.",
        fix_anchor_remedy(gap)
    ))
}

/// Whether `path` is in an archive folder: a component `archive`, and not below `docs/boxes/`. A
/// component, not a substring, so a directory such as `archived-notes/` does not count. Below
/// `docs/boxes/` there is no archive folder: `archive` there is the name of a box or a collection,
/// and an entry is archived by its `archived:` line.
pub(crate) fn in_archive_dir(path: &Path) -> bool {
    let parts: Vec<&std::ffi::OsStr> = path.components().map(|c| c.as_os_str()).collect();
    let below_boxes = parts
        .windows(2)
        .any(|w| w[0] == std::ffi::OsStr::new("docs") && w[1] == std::ffi::OsStr::new("boxes"));
    !below_boxes && parts.iter().any(|c| *c == std::ffi::OsStr::new("archive"))
}
/// Whether the record is a bug the fix-anchor checks cover: a `kind: bug` file, or a box entry
/// (catalog kind `entry`) whose frontmatter says `entry_kind: bug`. The match is exact: `Bug` and
/// `bug ` are other entry kinds. A file with no frontmatter, or frontmatter that does not parse, is
/// not a bug record. The catalog has no `entry_kind` column, so the entry kind is read from the
/// file, which both callers (`update`, `move`) already hold.
pub(crate) fn is_bug_record(kind: &str, content: &str) -> bool {
    match kind {
        "bug" => true,
        "entry" => crate::librarian::frontmatter::parse(content)
            .ok()
            .and_then(|(fm, _)| fm)
            .and_then(|fm| {
                fm.extra
                    .get("entry_kind")
                    .and_then(|v| v.as_str())
                    .map(|s| s == "bug")
            })
            .unwrap_or(false),
        _ => false,
    }
}

/// The key of the box that holds the file at `abs_path`: the collection folder of
/// `docs/boxes/<box>/<collection>/`. `None` when the path is in no box.
fn box_key_of(abs_path: &Path) -> Option<String> {
    let text = abs_path.to_string_lossy().replace('\\', "/");
    let boxes = format!("{}/", crate::librarian::lifecycle::layout::BOXES_DIR);
    let at = text.rfind(boxes.as_str())?;
    match crate::librarian::lifecycle::layout::place(&text[at..])? {
        Ok(placement) => Some(placement.address.collection.as_str().to_string()),
        Err(_) => None,
    }
}

/// Where a box entry's closing advisory points: the readme of its box.
fn box_readme_pointer(abs_path: &Path) -> String {
    let key = box_key_of(abs_path).unwrap_or_else(|| "<key>".to_string());
    format!("the readme of its box (codescout box {key})")
}

/// Refuse to take a `fixed`/`mitigated` bug out of `terminal_status_without_fix_anchor`'s and
/// `fix_anchor_missing_patch_id`'s population unless it declares the recoverable pair
/// ([`declares_fix_pair`]): a patch-id next to the SHA, or `no_fix_commit:`. A SHA alone is
/// refused with its own hint, because the SHA is the half that orphans at rebase.
///
/// **Why at the transition, not in the check.** The check selects live `fixed`/`mitigated`
/// records and skips archive paths, deliberately: of 355 archived files, 297 predated the rule
/// and are "stale instructions, not open debt". So the flip to `archived` (in `update`) and the
/// move under `archive/` (in `move`) are the last moments the guide's "record the pair AT archive
/// time" can be enforced, and before this guard both passed silently. Measured 2026-09-28 at
/// `8dfc251e`: 30 of the 54 bug files archived 2026-09-21..27 carry neither a pointer nor
/// `no_fix_commit:` (an upper bound, since it includes `wontfix`).
/// docs/issues/archive/2026-09-28-archived-without-fix-provenance-is-unchecked.md
///
/// `content` is the file AS IT WILL BE after the call, so an `update` that adds the section and
/// archives in one call passes. `wontfix` and every non-bug kind are out of scope, as they are
/// for the check.
pub(crate) fn refuse_unanchored_archive(
    kind: &str,
    status: &str,
    content: &str,
    surface: &str,
) -> Result<()> {
    if !is_bug_record(kind, content)
        || !matches!(status, "fixed" | "mitigated")
        || declares_fix_pair(content)
    {
        return Ok(());
    }
    // A `kind: bug` file leaves doctor's sweep when it is archived. A box entry was never in the
    // sweep (it selects `kind = 'bug'`), so its refusal gives the reason that holds for it: the
    // fix would have no pointer left.
    let (patch_id_reason, anchor_reason) = if kind == "bug" {
        (
            "archiving it would take it out of `fix_anchor_missing_patch_id`, the only check that asks for the patch-id",
            "archiving it would take it out of `terminal_status_without_fix_anchor`, the only check that asks for one",
        )
    } else {
        (
            "archiving it would leave the fix without a pointer that survives the rebase",
            "archiving it would leave the fix without any pointer to it",
        )
    };
    // Two states reach here and they owe different edits, so they get different text: a record
    // that declared NOTHING owes both bullets; one that declared a SHA owes the half that
    // survives a rebase. Telling the second "declares no fix anchor" contradicts the file its
    // author is looking at.
    if declares_fix_anchor(content) {
        return Err(LibrarianRecoverableError::with_hint(
            format!(
                "doc(action=\"{surface}\") refused: this `{status}` bug declares a fix SHA but no \
                 patch-id, and a SHA alone orphans on the next rebase (`experiments` is rebased \
                 after every ship); {patch_id_reason}"
            ),
            format!(
                "{} One update may add it and archive in the same call. Then archive.",
                fix_anchor_remedy(FixAnchorGap::PatchId)
            ),
        ));
    }
    Err(LibrarianRecoverableError::with_hint(
        format!(
            "doc(action=\"{surface}\") refused: this `{status}` bug declares no fix anchor, and \
             {anchor_reason}"
        ),
        format!(
            "{} One update may add it and archive in the same call. Then archive.",
            fix_anchor_remedy(FixAnchorGap::Nothing)
        ),
    ))
}

/// `archived_fix_sha_unresolvable`: an archived bug file whose declared fix SHA no longer
/// names an object in this repo.
///
/// **Why this exists, measured 2026-08-19:** archived bug files carry the only record of
/// which commit fixed what, and nothing re-reads `archive/`. A SHA is positional — it dies
/// when `experiments` is rebased, which happens after every ship — so the pointer rots
/// silently. Subject-keyword recovery of a dead one returned 2–153 ambiguous candidates.
/// That is why the `patch-id` now rides alongside, and why this check reports it: the
/// remedy travels with the finding instead of being looked up afterwards.
///
/// **Scanned population: the STRUCTURED form only, and the report says so.** Of 350
/// archived files, 54 carry the `## Fix provenance` triple; the other 296 mention commits
/// in freeform prose. Sweeping those for hex would be worse than not checking them:
/// sampled prose includes `` `a45f1bd7` `` naming a *reproduction* commit, and `12707fe`
/// appearing as "suspected the recent refactor" and then "**Refactor 12707fe is
/// INNOCENT**". Reporting either as a dead fix SHA would be a confident wrong answer about
/// a commit the file itself exonerates — the exact failure mode
/// [`check_outside_managed_roots`] takes pains to avoid. Coverage is reported in
/// `catalog_health.archived_fix_shas` so a clean result cannot be read as "all 350 archived
/// fixes resolve".
///
/// **Resolvability, not reachability.** `revparse_single` failing means the object is gone
/// from the database. A commit that resolves but is unreachable from any ref is a weaker,
/// different question — orphaned-but-not-yet-collected is the normal state of a
/// cherry-picked fix's original, and flagging it would fire on healthy repos. CAP-7's
/// measurement used the same predicate: "objects absent from the object DB, not merely
/// unreferenced".
///
/// Scoped to the active project's git root, like `fix=export_augmentations`: the catalog
/// spans every repo on the machine, and a SHA only means anything inside the repo that
/// minted it. Resolving a codescout SHA against a sibling repo would report every one of
/// them dead.
///
/// **Scans every bug row, not only archived ones** — `archived` in the check name is the
/// motivating case, not the filter. A fixed-but-unarchived file's pointer rots by the same
/// mechanism, and gating on path would make the check miss it during exactly the window
/// when someone might still remember the commit. Measured on this repo: 54 scanned, 324
/// skipped, of which 296 are archived and 28 are live.
///
/// Reports only; there is no `fix=`. Recovering a dead pointer means finding the commit by
/// patch-id, which is a search, not a repair.
fn scan_archived_fix_sha_unresolvable(
    ctx: &ToolContext,
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
) -> Result<(Vec<Violation>, Value)> {
    let Some(cp) = ctx.current_project.as_deref() else {
        return Ok((
            Vec::new(),
            json!({
                "note": "no active project, so there is no repo to resolve SHAs against — \
                         declared fix SHAs were NOT checked"
            }),
        ));
    };
    let Ok(repo) = git2::Repository::open(&cp.git_root) else {
        return Ok((
            Vec::new(),
            json!({
                "note": format!(
                    "{} is not a git repository, so declared fix SHAs were NOT checked",
                    crate::util::fs::RepoPath::from_path(&cp.git_root).into_string()
                )
            }),
        ));
    };

    let rows = scope.documents(
        conn,
        "SELECT id, abs_path FROM artifact WHERE kind = 'bug' ORDER BY abs_path",
        |d| d.kind == "bug",
    )?;

    let (mut scanned, mut skipped, mut cross_repo, mut out) = (0usize, 0usize, 0usize, Vec::new());
    for doc in &rows {
        let path = Path::new(&doc.abs_path);
        if !scope.admit_doc("archived_fix_sha_unresolvable", doc) {
            continue;
        }
        let Some(content) = scope.read_text(path) else {
            continue;
        };
        let pointers = structured_fix_pointers(&content);
        if pointers.is_empty() {
            skipped += 1;
            continue;
        }
        // `scanned` counts FILES; `unresolvable` counts POINTERS. A two-commit fix can
        // contribute two findings from one file, which is the point — verifying only the
        // first anchor would leave the second rotting exactly as if it were never recorded.
        scanned += 1;
        for (sha, patch_id) in &pointers {
            // `<repo>:<sha>` cites a commit in a SIBLING repo (memory `gotchas`).
            // This check is deliberately scoped to one repo, holds no map from prefix to
            // checkout path, and the sibling may not be on this machine at all. Handing the
            // whole token to revparse asks git for "the object at path <sha> inside a
            // tree-ish named <repo>" — which fails, so a perfectly good pointer was reported
            // dead and offered a patch-id remedy that cannot address another repo's commit.
            // Counted as not-checked rather than resolved elsewhere: guessing a checkout path
            // would trade one false positive for an unbounded one.
            // docs/issues/archive/2026-08-26-doctor-reports-a-cross-repo-fix-sha-as-dead.md
            if sha.contains(':') {
                cross_repo += 1;
                continue;
            }
            if repo.revparse_single(sha).is_ok() {
                continue;
            }
            let remedy = match patch_id {
                Some(p) => format!(
                    "Recover it by patch-id `{p}` — a content hash of the diff, invariant under \
                 rebase and cherry-pick. Use redirects, not pipes (a capture keeps at most 4 MiB of an \
                 unbounded `git log -p`, and Iron Law 3 refuses the pipe when none can be kept): \
                 `git log --all -p > /tmp/all.patch` \
                 then `git patch-id --stable < /tmp/all.patch > /tmp/ids.txt` and grep it."
                ),
                None => "No patch-id was recorded next to it, so there is no content-addressed \
                     way back: recovery means subject-keyword search, which returned 2-153 \
                     ambiguous candidates when measured. Record the pair on future fixes."
                    .to_string(),
            };
            out.push(doc.violation(
                "archived_fix_sha_unresolvable",
                format!(
                    "declared fix SHA `{sha}` no longer names an object in this repo. A SHA is \
                 positional and dies when `experiments` is rebased, which happens after every \
                 ship; nothing re-reads `archive/`, so this rots unobserved. {remedy}"
                ),
            ));
        }
    }

    let health = json!({
        "scanned": scanned,
        "skipped_no_structured_pointer": skipped,
        "skipped_cross_repo_pointer": cross_repo,
        "unresolvable": out.len(),
        "note": "Only files carrying the `## Fix provenance` triple are checked. Files that \
                 mention commits in freeform prose are SKIPPED, not passed: sweeping prose for \
                 hex would flag reproduction and exonerated-suspect commits as dead fixes. \
                 `skipped_cross_repo_pointer` counts `<repo>:<sha>` citations, which name a \
                 commit in a sibling repo and cannot be resolved from here — they were NOT \
                 verified, so a zero `unresolvable` does not mean every declared fix resolves.",
    });
    Ok((out, health))
}
/// Backticked tokens that look like an abbreviated commit hash: 7–12 hex characters, at
/// least one of them a letter.
///
/// Narrow on purpose, in three ways. **16** hex is a catalog artifact id and **40** is a
/// patch-id, so both lengths are excluded — including them would report a bug file's own id
/// as a stray commit reference. Requiring a letter drops line numbers and version digits,
/// which are all-hex by accident. And the result is used only to say *hashes are present*,
/// never to claim one of them is the fix: [`scan_archived_fix_sha_unresolvable`] documents
/// at length why sweeping prose for hex and calling the result a fix SHA produces confident
/// wrong answers about reproduction commits and exonerated suspects.
///
/// **Fences are skipped and backticks pair PER LINE, because global parity is not robust.**
/// The first cut split the whole file on backticks and took alternate spans, which assumes
/// every backtick pairs. One that does not inverts every span after it. Measured on
/// `2026-08-18-three-ledgers-own-prefix-t-…`: a lone `` ` `` inside a fenced `grep` pattern
/// (`'^#\{1,6\}[[:space:]]\+`\?T-[0-9]\+'`) left 393 backticks in the file, 71 of them before
/// line 60 — so `c7bdfd22` read as prose and the file reported zero hashes while carrying
/// three occurrences of one. Per-line pairing confines a stray backtick to its own line, and
/// inline code does not span lines, so nothing legitimate is lost.
fn commit_like_hashes(content: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut in_fence = false;
    for line in content.lines() {
        // A fence toggles on any ``` line — including ```rust. Content inside is quoted
        // material, not this document's own references, and it is where stray backticks live.
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        for span in line.split('`').skip(1).step_by(2) {
            let plausible = (7..=12).contains(&span.len())
                && span
                    .chars()
                    .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
                && span.chars().any(|c| c.is_ascii_alphabetic());
            if plausible && !out.iter().any(|s| s == span) {
                out.push(span.to_string());
            }
        }
    }
    out
}

/// `terminal_status_without_fix_anchor`: a live bug file that is `fixed` or `mitigated` but
/// declares no `## Fix provenance` pointer, so nothing records which commit closed it.
///
/// **The complement of [`scan_archived_fix_sha_unresolvable`], and the larger population.**
/// That check verifies a declared SHA still resolves; it cannot fire on a record that
/// declares none — and absence is the common case, since the SHA-plus-patch-id rule landed
/// 2026-08-19 and everything written before it is unanchored by default.
///
/// **Live files only, and that is a measurement rather than a preference.** Of 355 archived
/// bug files, 58 carry the structured pointer and 297 do not; reporting those would be 297
/// findings against archived records, which are stale instructions, not open debt.
/// Of 14 live terminal files, 4 are anchored and 10 are not. The check fires where the
/// remedy is still cheap and still owed: `docs/issues/_TEMPLATE.md` requires the anchor
/// **before archiving**, so a live terminal record is exactly the one about to need it.
///
/// **`wontfix` is excluded** — nothing was fixed, so no commit exists to point at. `fixed`
/// and `mitigated` both imply a change landed.
///
/// **A record can declare that it owes nothing, via `no_fix_commit:` in frontmatter.** A
/// mitigation that was a doc note or a workaround has no commit, and with no way to say so
/// the check would nag those records forever until someone silenced it wholesale. Same shape
/// as `unverified:`: absence means an anchor is owed, presence discharges it, and an empty
/// value counts as absent because presence is what a query reads.
///
/// **Names the misleading case separately, because it is the one a reader gets wrong — and
/// it is the majority, not a sub-case.** A file with no declared anchor but with commit-like
/// hashes in its prose READS as anchored. Measured 2026-08-19 on this repo, **8 of the 9**
/// findings carry such hashes and exactly one is plainly hash-free; the hashes are typically
/// the commit the bug was OBSERVED at, sitting in an `Environment` line. (Two earlier figures
/// for this were wrong and are worth knowing: a hand-inspection said *three*, because its
/// probe counted the word "SHA" rather than hashes and so never opened the three heaviest
/// carriers; and the check's own first run said *seven*, because [`commit_like_hashes`] paired
/// backticks across the whole file. Each instrument was measuring a property adjacent to the
/// one being reasoned about.) Stating
/// *"hashes are present, none declared as the fix"* is safe; naming one as the fix is the
/// confident wrong answer this module refuses to give.
///
/// Reports only; there is no `fix=`. Recovering a fix SHA is research, and a wrong anchor is
/// worse than an absent one.
///
/// **Emits two check names from one loop, because there are two states and the existing check's
/// population must not move.** `terminal_status_without_fix_anchor` is the record that declares
/// nothing. `fix_anchor_missing_patch_id` is the record that declares a SHA and no patch-id —
/// previously discharged outright, though the SHA is the half that orphans at rebase
/// ([`declares_fix_pair`]). Each is admitted under its OWN name, so each is counted under its own
/// name when scoped out, and both are in `ROW_GRAIN_SCOPED_CHECKS`.
/// docs/issues/archive/2026-09-20-the-fix-anchor-check-accepts-a-sha-with-no-patch-id.md
fn scan_terminal_status_without_fix_anchor(
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
) -> Result<Vec<Violation>> {
    let rows = scope.documents(
        conn,
        "SELECT id, abs_path, status FROM artifact \
         WHERE kind = 'bug' AND status IN ('fixed', 'mitigated') \
         ORDER BY abs_path",
        |d| d.kind == "bug" && ["fixed", "mitigated"].contains(&d.status.as_str()),
    )?;

    let mut out = Vec::new();
    for doc in &rows {
        let (abs_path, status) = (&doc.abs_path, &doc.status);
        let path = Path::new(abs_path);
        // Archived records are out of scope. Match a path COMPONENT rather than a substring,
        // so a repo that happens to live under a directory named `archive` does not silence
        // its entire issue tree.
        if in_archive_dir(path) {
            continue;
        }
        let Some(content) = scope.read_text(path) else {
            continue;
        };
        if declares_fix_pair(&content) {
            continue;
        }
        // A SHA is declared and no patch-id parses next to it. Its own check name, so the
        // absent-anchor population above does not move and the state is queryable by name.
        // docs/issues/archive/2026-09-20-the-fix-anchor-check-accepts-a-sha-with-no-patch-id.md
        if declares_fix_anchor(&content) {
            if !scope.admit_doc("fix_anchor_missing_patch_id", doc) {
                continue;
            }
            let shas: Vec<String> = structured_fix_pointers(&content)
                .into_iter()
                .map(|(sha, _)| format!("`{sha}`"))
                .collect();
            out.push(doc.violation(
                "fix_anchor_missing_patch_id",
                format!(
                    "status is `{status}` and a fix SHA is declared ({}) but no patch-id parses \
                     next to it. The SHA is positional and orphans when `experiments` is rebased, \
                     which happens after every ship; the patch-id is a content hash of the diff \
                     and is the half that survives. Give the patch-id its own bullet under the \
                     SHA — `- **patch-id:** ` followed by a backticked id from \
                     `git show <sha> | git patch-id --stable` (docs/RELEASE.md § Citing a fix). \
                     The label must START its line, outside any fence: a patch-id written on \
                     the SAME line as the SHA, or in prose, is not parsed. If the fix had no \
                     commit, say so in `no_fix_commit:` instead.",
                    shas.join(", ")
                ),
            ));
            continue;
        }

        if !scope.admit_doc("terminal_status_without_fix_anchor", doc) {
            continue;
        }
        // Two branches, because two different states reached this line. The decoy sentence
        // belongs to exactly one of them: it asserts the hashes are probably the commit the
        // bug was OBSERVED at, which is measured and right for a file with no section — and
        // wrong for a file whose author wrote a provenance section, where the hashes in it
        // are most likely the real fix, merely unparsed. Reusing it there would name a
        // confident wrong cause, which is what this check refuses to do elsewhere.
        let detail = if declares_fix_provenance_heading(&content) {
            format!(
                "status is `{status}` and a `Fix provenance` section IS present, but nothing \
                     in it parses as a pointer, so nothing records which commit closed this. The \
                     section's existence is not what is checked — two labelled bullets are, \
                     outside any fence: `- **SHA:** ` followed by a backticked sha, and \
                     `- **patch-id:** ` followed by a backticked id from \
                     `git show <sha> | git patch-id --stable`. Prose naming those same two \
                     hashes satisfies nothing, and a declaration inside a fence is read as a \
                     quotation rather than a claim. If the fix had no commit, say so in \
                     `no_fix_commit:` instead."
            )
        } else {
            let decoys = commit_like_hashes(&content);
            const DECOYS_SHOWN: usize = 4;
            let misleading = if decoys.is_empty() {
                String::new()
            } else {
                let shown: Vec<String> = decoys
                    .iter()
                    .take(DECOYS_SHOWN)
                    .map(|h| format!("`{h}`"))
                    .collect();
                let more = decoys.len().saturating_sub(DECOYS_SHOWN);
                let tail = if more > 0 {
                    format!(" (+{more} more)")
                } else {
                    String::new()
                };
                format!(
                    " It does not merely lack an anchor, it READS as anchored: {} commit-like \
                         hash(es) sit in its prose — {}{} — none declared as the fix. Where this \
                         was measured, the hash was the commit the bug was OBSERVED at, so a \
                         reader scanning for provenance finds one and stops looking.",
                    decoys.len(),
                    shown.join(", "),
                    tail
                )
            };
            format!(
                "status is `{status}` but no `## Fix provenance` pointer is declared, so \
                     nothing records which commit closed this.{misleading} Record both lines — \
                     the SHA, and the patch-id from `git show <sha> | git patch-id --stable` — \
                     which the guide requires AT archive time; once the SHA orphans on a rebase, \
                     recovery measured 2-153 ambiguous candidates. If the mitigation had no \
                     commit, say that in `no_fix_commit:` rather than leaving it ambiguous."
            )
        };
        out.push(doc.violation("terminal_status_without_fix_anchor", detail));
    }
    Ok(out)
}

/// `non_terminal_status_with_fix_anchor`: a live bug file whose body DECLARES a structured fix
/// pointer while its frontmatter still says `open`, `taken` or `investigating`.
///
/// **The mirror of [`scan_terminal_status_without_fix_anchor`], and since 2026-09-20 the two
/// are inverses over ONE grammar rather than two parsers disagreeing about what a patch-id
/// means.** Both read [`structured_fix_pointers`]: the sibling fires on its ABSENCE under a
/// terminal status, this one on its PRESENCE under a non-terminal one. The class is *the
/// queryable field and the prose disagree, and only the prose is true*. One direction — a
/// `fixed` record that overstates — is detectable from **fields alone** (`status` plus the
/// presence of `unverified:`), and got two checks. This direction needs a fix anchor that lives
/// only in the **body**, so no frontmatter predicate can express it, and got none. That is a
/// boundary of the cheap instrument rather than an omission, which is precisely why the check
/// is worth its cost.
///
/// **Why it matters that nobody notices.** The author who writes the fix record knows the bug
/// is fixed; re-reading their own file, the stale `open` reads as a formality already
/// discharged — knowing it is done is exactly what removes the prompt to check. The party
/// misled is a later triage session, which never talks to them. `OB-1` § *the third position*.
///
/// Measured 2026-09-02: two records carried a fix SHA, a patch-id, a named regression test and
/// a green gate while reading `status: open`. A peer's *terminal-but-unarchived* scan returned
/// a correct **0** over them — its predicate never examines a record whose status understates —
/// and that zero reached the peer's operator before a reader opened the bodies.
/// docs/issues/archive/2026-09-02-a-finished-bug-record-has-no-queryable-way-to-say-so.md
///
/// # A claim has a SHAPE, and that is the escape this check owes
///
/// **Only `- **SHA:**` / `- **patch-id:**` bullets outside a fence declare an anchor. A
/// patch-id in running prose is a MENTION and fires nothing.** The check shipped reading prose,
/// on the reasoning that a 40-hex following the literal `patch-id` is produced by one act only
/// — `git show <sha> | git patch-id --stable`, which nobody performs except to close a bug.
/// That premise is false, because `CLAUDE.md` instructs authors to cite ANY commit by SHA *and*
/// patch-id, so the label is corpus-wide vocabulary rather than a fix marker. A record citing a
/// NEIGHBOUR's anchor was read as claiming its own, and the only way to silence the finding was
/// an `unverified:` asserting something untrue — a false positive paid for in corpus integrity.
/// Narrowing the scan to a `## Fix` section first (2026-09-02) cut that from 4-false-of-5 to
/// 1-false-of-2 and could not remove it, because the two uses are byte-identical inside any
/// section. `CLAUDE.md` § *Parsers Over a Namespace*: a scheme that interprets every token in
/// its namespace owes an escape for *mention*. Prose is now that escape, and it is the
/// UNMARKED form, so an author citing a neighbour needs to know nothing to get it right.
/// docs/issues/archive/2026-09-13-fix-anchor-check-reads-a-cited-patch-id-as-a-claim.md
///
/// **This is a RECALL trade, so here is what it cost, with its unit, instant and tree.**
/// Measured 2026-09-20T13:24Z at tree `2ef766f455a336df4d9fa904aada11a99a5aa0d5`, over the
/// **59** non-terminal bug records in live `docs/issues/` (archive excluded, as this check
/// excludes it): **2 records** carried a prose patch-id the old grammar read as an anchor, and
/// **0 records** carry a structured pointer. Of the 2, one is the false positive above and one
/// is a genuine landed half; both were already discharged by a non-empty `unverified:`, so the
/// check reported 0 before this change and reports 0 after — a no-op, with no record in the
/// corpus needing a rewrite, and the change runs in the direction that cannot red an author's
/// file. What IS given up: an author who records a real fix in PROSE and forgets to flip status
/// used to fire here and no longer does. They are still caught the moment status goes terminal,
/// by the sibling. **And the shape is reachable rather than decoration** — 167 of 833 archived
/// bug records carry it, `docs/issues/_TEMPLATE.md` prescribes it at archive time, and
/// [`scan_terminal_status_without_fix_anchor`] refuses a terminal record that omits it — so the
/// window this check watches is *provenance written, status not yet flipped*, and a corpus-wide
/// **0** today means that window is empty, not that the check is unreachable.
///
/// **`zombie` is excluded, for [`scan_terminal_status_without_fix_anchor`]'s `wontfix` reason
/// read from the other end.** `zombie` means *no longer observed, root cause unconfirmed* — a
/// record that was fixed once, recurred, and is being watched. Its fix anchor is genuine and
/// its non-terminal status is correct, so firing would demand a status change that is wrong.
///
/// **A record can declare that it knows, via a non-empty `unverified:`.** A partial fix whose
/// landed half has a patch-id is legitimately still open; the field defined as *what the status
/// does not establish* is exactly where that belongs, so the check reuses it rather than
/// inventing a second escape. Empty counts as absent, matching the sibling and the guide:
/// presence is what a query reads.
///
/// Reports only; there is no `fix=`. The right status may be `mitigated` rather than `fixed`,
/// and a partial fix cancels terminality outright — flipping it here would be the confident
/// wrong answer this module refuses to give.
fn scan_non_terminal_status_with_fix_anchor(
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
) -> Result<Vec<Violation>> {
    let rows = scope.documents(
        conn,
        "SELECT id, abs_path, status FROM artifact \
         WHERE kind = 'bug' AND status IN ('open', 'taken', 'investigating') \
         ORDER BY abs_path",
        |d| d.kind == "bug" && ["open", "taken", "investigating"].contains(&d.status.as_str()),
    )?;

    let mut out = Vec::new();
    for doc in &rows {
        let (abs_path, status) = (&doc.abs_path, &doc.status);
        let path = Path::new(abs_path);
        // Same path-COMPONENT test as the sibling: a repo living under a directory named
        // `archive` must not silence its whole issue tree.
        if in_archive_dir(path) {
            continue;
        }
        let Some(content) = scope.read_text(path) else {
            continue;
        };
        // The SAME parser the sibling discharges on, over the SAME input, so the two checks
        // cannot drift into disagreeing about what counts as a declaration. Reading a narrower
        // slice here — a `## Fix` section, say — would break that inverse property, and it is
        // what the prose-reading version needed in order to be wrong less often.
        let anchors = structured_fix_pointers(&content);
        if anchors.is_empty() {
            continue;
        }
        if let Ok((Some(fm), _)) = crate::librarian::frontmatter::parse(&content) {
            if let Some(raw) = fm.extra.get("unverified") {
                let declared = match raw {
                    Value::Null => String::new(),
                    Value::String(s) => s.trim().to_string(),
                    other => other.to_string(),
                };
                if !declared.is_empty() {
                    continue;
                }
            }
        }

        let shown: Vec<String> = anchors
            .iter()
            .take(2)
            .map(|(sha, patch_id)| match patch_id {
                Some(p) => format!("`{sha}` (patch-id `{p}`)"),
                None => format!("`{sha}`"),
            })
            .collect();
        if !scope.admit_doc("non_terminal_status_with_fix_anchor", doc) {
            continue;
        }
        out.push(doc.violation(
            "non_terminal_status_with_fix_anchor",
            format!(
                "status is `{status}` but the body DECLARES {} structured fix pointer(s) — {} \
                 — in the `- **SHA:**` / `- **patch-id:**` shape \
                 written only when closing a bug. The queryable field and the declaration \
                 disagree and only the declaration is true, so every triage query hands this out \
                 as unstarted work. Flip to `fixed` or `mitigated` with `closed:`, or — if the \
                 fix is partial and the record is legitimately open — say so in `unverified:`, \
                 which discharges this check. Only the bullet SHAPE is read: a patch-id in \
                 running prose is a MENTION and declares nothing, and a declaration inside a \
                 fence is a quotation, so citing a neighbour's fix anchor needs no escape beyond \
                 writing it as prose. This is a worklist, not a verdict: the check cannot tell a \
                 complete fix from a landed half.",
                anchors.len(),
                shown.join(", ")
            ),
        ));
    }
    Ok(out)
}

/// Every `docs/issues/…​.md` path token appearing literally in `content`.
///
/// **Whitespace terminates a token, so a citation WRAPPED across two lines is invisible
/// here.** That is a real blind spot and it is not hypothetical: `src/librarian/tools/find.rs`
/// carried one, split as `docs/issues/2026-09-02-chunk-line-ranges-are-body-relative-` /
/// `but-published-as-file-lines.md`, which survived the path-shaped grep that found its
/// sixteen siblings. Rejoining wrapped comment text before matching would fix it and is
/// deliberately not done here: it needs a comment-syntax model per language, and a scanner
/// that guesses at continuation would start reporting citations nobody wrote. The cost is
/// under-reporting, which is the safe direction for a worklist — and it is stated in the
/// health block rather than only here, because the reader of a `0` is not the reader of this
/// comment.
fn cited_issue_paths(content: &str) -> std::collections::BTreeSet<String> {
    const NEEDLE: &str = "docs/issues/";
    let mut out = std::collections::BTreeSet::new();
    let mut from = 0usize;
    while let Some(rel) = content[from..].find(NEEDLE) {
        let start = from + rel;
        let Some(off) = content[start..].find(".md") else {
            break;
        };
        let end = start + off + ".md".len();
        let token = &content[start..end];
        if !token.chars().any(char::is_whitespace) {
            out.insert(token.to_string());
        }
        from = end;
    }
    out
}

/// What [`paths_touched_since`] read, and the walk's disclosure of its own bounds.
///
/// - `ceiling_reached`: a commit existed beyond `max_commits` that was never read. On a long
///   history this is the ORDINARY state (measured 2026-10-17: `true` on every call on this
///   repo, 7,739 commits against 4,000) and says nothing about whether an answer could
///   change, so it must not be read as a warning. A history of exactly `max_commits`
///   commits is complete and returns `false`.
/// - `ceiling_reached_in_window`: the ceiling was reached AND the last commit walked is still
///   at or after `cutoff_epoch_secs`, so the unread tail may hold commits inside the window
///   and `paths` is a LOWER BOUND on "touched since the cutoff". This is the harmful case.
///   It is conservative: committer times are not monotonic, so an unread commit newer than
///   the last walked one cannot be ruled out by this walk — `true` means "may be partial",
///   never "is wrong". When the last walked commit is older than the cutoff, the walk has
///   passed the whole window and the unread tail is only older history.
/// - `unavailable`: the history could not be opened at all (`revwalk` or `push_head` failed,
///   e.g. an unborn HEAD), so `paths` is empty because nothing was READ, not because nothing
///   was touched. Distinct from both flags above, and from a walk that completed.
struct TouchedWalk {
    paths: std::collections::HashSet<String>,
    ceiling_reached: bool,
    ceiling_reached_in_window: bool,
    unavailable: bool,
}

/// Repo-relative paths touched by any commit newer than `cutoff_epoch_secs`.
///
/// **Bounded twice, and both bounds matter.** By time, because the question is only about
/// recent history; and by `max_commits`, because `git2::Sort::TIME` orders by committer
/// timestamp, which is **not monotonic** across merges and rebases — so stopping at the first
/// commit older than the cutoff would silently truncate on any branch whose parent is newer
/// than its child. Walking to a hard commit ceiling instead costs a fixed amount and cannot
/// be wrong in a way that varies by repo shape.
///
/// A commit with no parent (the root) is diffed against an empty tree, so an initial commit's
/// files count as touched. Missing that made a one-commit fixture report *nothing* recent,
/// which is the state every test repo is in.
///
/// **`candidates` narrows the question, not the bounds.** `Some(paths)` restricts each commit's
/// diff to those literal paths (never patterns), so `paths` then holds only the candidates a
/// walked commit touched; `None` returns every touched path. `Some(&[])` asks about no path and
/// returns none rather than every path. The ceiling and window flags below are the same either
/// way, because the walk over commits is the same.
///
/// The returned [`TouchedWalk`] says whether the ceiling bit, and whether it bit INSIDE the
/// window (the only case where `paths` can be wrong); consumers that read absence from
/// `paths` as "not recently touched" must carry those flags to whoever reads their result.
fn paths_touched_since(
    repo: &git2::Repository,
    cutoff_epoch_secs: i64,
    max_commits: usize,
    candidates: Option<&[String]>,
) -> TouchedWalk {
    let mut out = TouchedWalk {
        paths: std::collections::HashSet::new(),
        ceiling_reached: false,
        ceiling_reached_in_window: false,
        unavailable: false,
    };
    let Ok(mut walk) = repo.revwalk() else {
        out.unavailable = true;
        return out;
    };
    if walk.push_head().is_err() {
        out.unavailable = true;
        return out;
    }
    let _ = walk.set_sorting(git2::Sort::TIME);
    // The candidates as a diff filter, built once for the whole walk. Literal, because a
    // candidate is a file name (`a[1].rs` is a name, not a character class).
    let mut diff_opts = candidates.map(|asked| {
        let mut opts = git2::DiffOptions::new();
        opts.disable_pathspec_match(true);
        for path in asked {
            opts.pathspec(path);
        }
        opts
    });
    // Committer time of the last commit actually read; `None` until one is.
    let mut last_walked_secs: Option<i64> = None;
    for (seen, oid) in walk.flatten().enumerate() {
        if seen >= max_commits {
            // Reached only when a commit exists BEYOND the ceiling, so a history of exactly
            // `max_commits` is complete and is not flagged. A walk that read no commit at all
            // cannot show it passed the window, so it counts as in-window.
            out.ceiling_reached = true;
            out.ceiling_reached_in_window = last_walked_secs.is_none_or(|t| t >= cutoff_epoch_secs);
            break;
        }
        let Ok(commit) = repo.find_commit(oid) else {
            continue;
        };
        last_walked_secs = Some(commit.time().seconds());
        if commit.time().seconds() < cutoff_epoch_secs {
            continue;
        }
        // An empty candidate list asks about no path. A diff with no pathspec would return
        // every path, so the commit is still counted and timed above and skipped here.
        if candidates.is_some_and(<[String]>::is_empty) {
            continue;
        }
        let Ok(tree) = commit.tree() else { continue };
        let parent_tree = commit.parent(0).ok().and_then(|p| p.tree().ok());
        let Ok(diff) =
            repo.diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), diff_opts.as_mut())
        else {
            continue;
        };
        for delta in diff.deltas() {
            for file in [delta.new_file(), delta.old_file()] {
                if let Some(p) = file.path().and_then(|p| p.to_str()) {
                    out.paths.insert(p.replace('\\', "/"));
                }
            }
        }
    }
    out
}

/// `open_bug_cited_from_source` and `open_bug_under_live_edit`, with the production walk
/// ceiling pinned. The whole of the check is documented on
/// [`scan_open_bug_cited_from_source_walking`]; this wrapper exists so the ceiling is one
/// constant and the tests can still inject a small one.
fn scan_open_bug_cited_from_source(
    ctx: &ToolContext,
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
) -> Result<(Vec<Violation>, Value)> {
    /// Hard ceiling on the revwalk, independent of the time bound. See [`paths_touched_since`].
    /// Reaching it is disclosed as `walk_truncated` in the health block this returns.
    // cap-class: RESULT_CAP doctor.recently_touched_walk — probed
    const MAX_WALK_COMMITS: usize = 4000;
    scan_open_bug_cited_from_source_walking(ctx, scope, conn, MAX_WALK_COMMITS)
}

/// `open_bug_cited_from_source`: a live bug file whose path is cited from a **source** file,
/// where the citation has been sitting unchanged long enough to have settled.
///
/// **The signal, and why the existing checks cannot see it.**
/// [`scan_non_terminal_status_with_fix_anchor`] fires on an open bug that *records* a fix
/// anchor. That is the right question when the record was updated and the status was not — but
/// it needs the FILE to know something. When a fix lands and nobody touches the bug file at
/// all, there is no anchor, so that check reads `0`: a true answer to a question nobody asked.
///
/// Measured 2026-09-06 on this repo. A severity-ranked triage of 13 live `high` bug files
/// found **four** whose fixes had already shipped — `6f032dbd`, `36afd405` and `fdad1a99`
/// (which closed two) — with gaps of 3 days, 4 days and *same day*.
/// `non_terminal_status_with_fix_anchor` reported none of them, correctly. What every one of
/// them DID have was a doc comment in the fixing commit citing the bug file by path:
/// `retrieval/artifact.rs:99`, `catalog/find.rs:306`, `catalog/chunk.rs:60`,
/// `entry_token.rs:132` and a file since deleted.
///
/// **Two false-positive classes it is built against**, both observed live the same day and
/// both raised by the session that wrote two of the four fixes:
///
/// 1. **A fix in flight legitimately cites its still-open bug.**
///    `src/librarian/reindex_progress.rs` cited a live bug file in its module docs for a whole
///    session before that bug was archived. A check without a settling period fires on the
///    working tree of whoever is doing the very thing it exists to reward.
/// 2. **Doc comments cite bugs as RATIONALE, not as "I fixed this"** — *"this is why X is
///    shaped this way, see `<bug>`"*. The path alone cannot separate those, and no amount of
///    parsing will: the two are distinguished by intent, not syntax.
///
/// Both are answered by the same shape, and it is the reason this is a **worklist rather than
/// a verdict**: fire only once the citing file has been unmodified and uncommitted-against for
/// `SETTLE_DAYS`, and phrase the finding as "check whether this shipped". (1) becomes
/// impossible by construction; (2) stays possible and is merely noisy, which is the acceptable
/// direction — a rationale citation costs the reader one look, a missed shipped fix costs a
/// triage.
///
/// **`.md` is excluded from the scanned population on purpose.** One document citing another
/// is ordinary cross-referencing and carries no claim about code; it is the *source* citation
/// that means someone edited code because of this bug. Including markdown would flood the
/// check with every tracker that mentions a bug id.
///
/// Reports only; there is no `fix=`. The right action might be archiving the bug, recording a
/// fix anchor, or nothing at all — and the check cannot tell which, by construction.
fn scan_open_bug_cited_from_source_walking(
    ctx: &ToolContext,
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
    max_walk_commits: usize,
) -> Result<(Vec<Violation>, Value)> {
    /// How long a citation must sit unchanged before it counts as settled. Seven days is
    /// longer than the observed in-flight window (one session) and shorter than the observed
    /// staleness (3-4 days at notice, and those had already been missed).
    const SETTLE_DAYS: i64 = 7;
    /// Extensions treated as SOURCE — see the doc comment on why `.md` is absent.
    const SOURCE_EXTENSIONS: &[&str] = &["rs", "py", "mjs", "js", "ts", "sh"];

    let Some(cp) = ctx.current_project.as_deref() else {
        return Ok((
            Vec::new(),
            json!({ "note": "no active project, so no source tree was walked — \
                             source citations of live bug files were NOT checked" }),
        ));
    };
    let Ok(repo) = git2::Repository::open(&cp.git_root) else {
        return Ok((
            Vec::new(),
            json!({ "note": format!(
                "{} is not a git repository, so citation age cannot be established and \
                 source citations of live bug files were NOT checked",
                crate::util::fs::RepoPath::from_path(&cp.git_root).into_string()
            )}),
        ));
    };

    let rows = scope.documents(
        conn,
        "SELECT id, abs_path, status FROM artifact \
         WHERE kind = 'bug' AND status IN ('open', 'taken', 'investigating') \
         ORDER BY abs_path",
        |d| d.kind == "bug" && ["open", "taken", "investigating"].contains(&d.status.as_str()),
    )?;

    // Repo-relative path -> the live bug at it. Keyed this way because that is the form a
    // source comment writes, and the form the walk will hand back.
    let mut live_by_rel: std::collections::HashMap<String, ScanDoc> = Default::default();
    for doc in rows {
        let path = Path::new(&doc.abs_path);
        // BOTH checks this scan emits must record the refusal. They share one population, so
        // a row scoped out is scoped out of both; admitting under only the older name would
        // leave `open_bug_under_live_edit` reporting a zero that means "nothing was looked
        // at" in exactly the same bytes as "nothing was found".
        let admit_cited = scope.admit_doc("open_bug_cited_from_source", &doc);
        let admit_live_edit = scope.admit_doc("open_bug_under_live_edit", &doc);
        if !admit_cited || !admit_live_edit {
            continue;
        }
        // Same path-COMPONENT test as the sibling checks: a repo living under a directory
        // named `archive` must not silence its whole issue tree.
        if in_archive_dir(path) {
            continue;
        }
        let Ok(rel) = path.strip_prefix(&cp.git_root) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        live_by_rel.insert(rel, doc);
    }
    let live_bug_count = live_by_rel.len();

    // Slug -> the live bug's rel_path. A citation written while a fix is IN FLIGHT names the
    // path the record is about to have, not the one it has. Measured 2026-09-16: an
    // uncommitted test block cited `docs/issues/archive/<slug>.md` while the bug still sat at
    // `docs/issues/<slug>.md`, so an exact-path lookup dropped the only signal that a session
    // was working it — the extractor found the token and the LOOKUP discarded it.
    //
    // Only `open_bug_under_live_edit` resolves through this map. `open_bug_cited_from_source`
    // keeps the exact-path match it shipped with: widening a SETTLED-citation check is a
    // different decision from widening an in-flight one, and it is not the one being made here.
    let live_by_slug: std::collections::HashMap<String, String> = live_by_rel
        .keys()
        .filter_map(|rel| {
            Path::new(rel)
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| (s.to_string(), rel.clone()))
        })
        .collect();

    // Bug rel_path -> the source files citing it, repo-relative.
    let mut citations: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    // The same, resolved by SLUG rather than by exact path — a superset, and the population
    // `open_bug_under_live_edit` reads.
    let mut slug_citations: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    let mut source_files_scanned = 0usize;
    for entry in ignore::WalkBuilder::new(&cp.git_root)
        .standard_filters(true)
        .build()
        .flatten()
    {
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let is_source = entry
            .path()
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| SOURCE_EXTENSIONS.contains(&e));
        if !is_source {
            continue;
        }
        let Some(content) = scope.read_text(entry.path()) else {
            continue;
        };
        source_files_scanned += 1;
        let Ok(rel) = entry.path().strip_prefix(&cp.git_root) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        for token in cited_issue_paths(&content) {
            if live_by_rel.contains_key(&token) {
                citations
                    .entry(token.clone())
                    .or_default()
                    .push(rel.clone());
            }
            if let Some(bug_rel) = Path::new(&token)
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| live_by_slug.get(s))
            {
                slug_citations
                    .entry(bug_rel.clone())
                    .or_default()
                    .push(rel.clone());
            }
        }
    }

    let now = chrono::Utc::now().timestamp();
    let cutoff = now - SETTLE_DAYS * 24 * 60 * 60;
    // Only the files in `citations` are ever looked up in the touched set below, so only they
    // are asked about: each commit's diff then covers those paths, not the whole tree.
    let citing_files: Vec<String> = citations
        .values()
        .flatten()
        .cloned()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let walk = paths_touched_since(&repo, cutoff, max_walk_commits, Some(&citing_files));
    let recently_touched = &walk.paths;

    let mut unsettled = 0usize;
    let mut out = Vec::new();
    for (bug_rel, citing) in &citations {
        // A citing file that is uncommitted, or was committed inside the settling window, is
        // a fix in flight — false-positive class 1. BOTH tests are needed: the commit-age one
        // alone misses an edit that has not been committed at all, and the working-tree one
        // alone misses a fix that landed an hour ago.
        let settled: Vec<&String> = citing
            .iter()
            .filter(|f| {
                if recently_touched.contains(*f) {
                    return false;
                }
                match repo.status_file(Path::new(f)) {
                    Ok(s) => s.is_empty(),
                    // Unreadable status is not evidence of settling.
                    Err(_) => false,
                }
            })
            .collect();
        if settled.is_empty() {
            unsettled += 1;
            continue;
        }
        let Some(doc) = live_by_rel.get(bug_rel) else {
            continue;
        };
        let status = &doc.status;
        let shown: Vec<String> = settled.iter().take(2).map(|f| format!("`{f}`")).collect();
        let more = settled.len().saturating_sub(shown.len());
        let tail = if more > 0 {
            format!(" (+{more} more)")
        } else {
            String::new()
        };
        out.push(doc.violation(
            "open_bug_cited_from_source",
            format!(
                "status is `{status}` but {} source file(s) cite this bug by path — {}{} — and \
                 none has been edited or committed against for {SETTLE_DAYS} days. Code that \
                 names a bug file is usually code written BECAUSE of it, so the fix has \
                 probably shipped while the record stayed open. Measured 2026-09-06, four live \
                 `high` records on this repo were in exactly this state, with gaps of 3 days, \
                 4 days and same-day. CHECK, then archive with its SHA and patch-id, or record \
                 the anchor. This is a worklist, not a verdict: a doc comment may cite a bug as \
                 RATIONALE (\"this is why X is shaped this way\") rather than as a fix, and \
                 nothing in the path distinguishes the two.",
                settled.len(),
                shown.join(", "),
                tail
            ),
        ));
    }

    // ---- open_bug_under_live_edit ------------------------------------------------------
    // The complement of the filter above, and the reason this is a second CHECK rather than a
    // second scan: `settled` discards every citing file with a dirty working tree as false-
    // positive class 1, and that discarded set is the whole answer to a different question —
    // "is a session working this bug right now?". Same walk, same status calls, opposite
    // reading. Nothing new is read from disk to produce it.
    //
    // `taken` is excluded because those records already name a claimant and the four
    // `claim_*` checks own them. What is left is the gap this closes: a bug that is `open` or
    // `investigating`, which every triage query reports as free, while a session has
    // uncommitted work citing it. That state is invisible to the catalog — the signal lives in
    // a working tree, which no `doc(action="find")` can see.
    let mut under_live_edit = 0usize;
    for (bug_rel, citing) in &slug_citations {
        let Some(doc) = live_by_rel.get(bug_rel) else {
            continue;
        };
        let status = &doc.status;
        if status == "taken" {
            continue;
        }
        let mut dirty: Vec<&String> = citing
            .iter()
            .filter(|f| matches!(repo.status_file(Path::new(f)), Ok(s) if !s.is_empty()))
            .collect();
        dirty.sort();
        dirty.dedup();
        if dirty.is_empty() {
            continue;
        }
        under_live_edit += 1;
        let shown: Vec<String> = dirty.iter().take(2).map(|f| format!("`{f}`")).collect();
        let more = dirty.len().saturating_sub(shown.len());
        let tail = if more > 0 {
            format!(" (+{more} more)")
        } else {
            String::new()
        };
        out.push(doc.violation(
            "open_bug_under_live_edit",
            format!(
                "informational: status is `{status}` and no claimant is recorded, but {} \
                 source file(s) citing this bug have UNCOMMITTED changes — {}{}. A session is \
                 probably working it, and every triage query reports it as free: \
                 `doc(action=\"find\", kind=\"bug\", filter={{\"status\": …}})` reads the \
                 catalog, and this signal is in a working tree the catalog cannot see. ASK \
                 before you claim it — resolve the writer with \
                 `python3 bundled/file-provenance.py <path>`, which names the session and the \
                 socket. Do NOT mark it `taken` yourself: the claim belongs to whoever holds \
                 the edit, and claiming their work is the failure this exists to prevent. \
                 Measured 2026-09-16: a session reached an `open`, unclaimed bug whose filer \
                 had already written the regression test for it, uncommitted, in the file the \
                 fix needed — and the only thing that surfaced it was running provenance by \
                 hand. Worklist, not a verdict: a citation may be RATIONALE, and a dirty file \
                 may be dirty for an unrelated reason.",
                dirty.len(),
                shown.join(", "),
                tail
            ),
        ));
    }

    let health = json!({
        "live_bugs_in_scope": live_bug_count,
        "source_files_scanned": source_files_scanned,
        "source_extensions": SOURCE_EXTENSIONS,
        "bugs_cited_from_source": citations.len(),
        "suppressed_as_unsettled": unsettled,
        "settle_days": SETTLE_DAYS,
        // The recently-touched walk's own bounds, published where the reader of
        // `suppressed_as_unsettled` and of a zero in `open_bug_cited_from_source` looks.
        // Three fields, because one boolean cannot carry them:
        // - `walk_truncated`: the commit ceiling was reached while the last commit read was
        //   still inside the settle window, so a citing file's absence from the
        //   recently-touched set is a LOWER BOUND — this check may read a file as settled
        //   that a later, unread commit touched. The harmful case. `false` here does NOT
        //   mean the walk saw all of history; see `walk_ceiling_reached`.
        // - `walk_ceiling_reached`: the ceiling stopped the walk with commits unread. The
        //   ordinary state on a long history (every call on this repo, 2026-10-17), and
        //   harmless when `walk_truncated` is `false`: the walk had already passed the window.
        // - `walk_unavailable`: history could not be opened, so the set is empty because
        //   nothing was READ. Distinct from "walked to the end".
        // All always present, `false` included, so absence is never ambiguous.
        "walk_truncated": walk.ceiling_reached_in_window,
        "walk_ceiling_reached": walk.ceiling_reached,
        "walk_unavailable": walk.unavailable,
        "walk_max_commits": max_walk_commits,
        "bugs_under_live_edit": under_live_edit,
        "slug_resolved_citations": slug_citations.len(),
        "blind_to": "a citation WRAPPED across lines by a code formatter — whitespace \
                     terminates the path token, and one such citation existed in this repo. \
                     Markdown is excluded by design. A zero here means no SETTLED, \
                     single-line, source-file citation of a live bug was found — not that \
                     every live bug is genuinely unfixed. `open_bug_under_live_edit` inherits \
                     every one of those bounds and adds two: it sees only sessions that have \
                     CITED the bug from source, so a session working a bug without naming its \
                     path is invisible, and `.md`-only work is invisible for the same reason \
                     the settled check excludes markdown. Its zero is therefore never \
                     evidence that nobody is working anything.",
    });
    Ok((out, health))
}

/// `unterminated_fence`: a catalogued markdown file that reaches EOF with a fence still
/// open, so every line below the opener is read as code by any line-anchored scan.
///
/// **The failure this catches is silence, which is why nothing else catches it.** A
/// line-anchored field inside a fence is skipped — deliberately, so a worked example
/// teaching `**Valid:**` or `- **SHA:**` syntax is never read back as a declaration. An
/// unterminated fence turns that correct rule into a mute button for the rest of the file,
/// and the consumer cannot tell the difference: "declared nothing" and "declared, but
/// unreadable from line N" produce the identical empty result. Measured 2026-09-01 —
/// `docs/issues/archive/2026-08-30-shared-target-dir-feature-clobber-reds-the-cli-tests.md` had a
/// doubled delimiter at lines 53–54 and `doctor` reported *"no `## Fix provenance` pointer
/// is declared"* for a file that visibly contained one. True of the parse, false of the
/// file, and the reader is the one who pays.
///
/// **Delegates to [`FenceState`](crate::util::markdown_fence::FenceState) rather than
/// counting delimiters, and the distinction is not academic.** A parity count calls any
/// odd number of ``` lines unbalanced; a file using ```` to quote triple-fence syntax has
/// an odd count and is perfectly well formed. Counting would report it, wrongly, and that
/// file shape exists here *because* the sibling checks teach people to write worked
/// examples. `unterminated_fence_is_silent_on_a_quadruple_fenced_example` pins it.
///
/// **Reports the opener's FILE line**, not a body offset — a reader opens the file, and in
/// a ledger thousands of lines long "somewhere below here" is the whole remedy.
///
/// Archived files are included: a stray delimiter misparses wherever it sits, and
/// `scan_archived_fix_sha_unresolvable` already reads that population.
///
/// Reports only; there is no `fix=`. The repair is deleting or closing one delimiter, and
/// which of the two is correct is a content judgement about the surrounding prose.
fn scan_unterminated_fence(
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
) -> Result<Vec<Violation>> {
    let rows = scope.documents(
        conn,
        "SELECT id, abs_path FROM artifact ORDER BY abs_path",
        |_| true,
    )?;

    let mut out = Vec::new();
    for doc in &rows {
        let path = Path::new(&doc.abs_path);
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        // An unreadable file is `missing_file`'s finding or nobody's, never a silent
        // fence report — same best-effort shape as the sibling scans.
        let Some(content) = scope.read_text(path) else {
            continue;
        };

        // Track the line the CURRENTLY open fence was opened at. `FenceState` answers
        // whether we are inside one; it does not carry where that began, and where is
        // the entire value of the finding.
        let mut fence = crate::util::markdown_fence::FenceState::new();
        let mut opened_at: Option<usize> = None;
        for (idx, line) in content.lines().enumerate() {
            if fence.feed(line.trim_start()) {
                opened_at = if fence.in_fence() {
                    Some(idx + 1)
                } else {
                    None
                };
            }
        }
        if !fence.in_fence() {
            continue;
        }
        let line_note = match opened_at {
            Some(n) => format!("line {n}"),
            None => "an unlocatable line".to_string(),
        };

        if !scope.admit_doc("unterminated_fence", doc) {
            continue;
        }
        out.push(doc.violation(
            "unterminated_fence",
            format!(
                "a fence opened at {line_note} is never closed, so every line below it is \
                 read as code by line-anchored scans — `- **SHA:**`, `**Valid:**`, \
                 `**Rests on:**`. Those scans then report NOTHING DECLARED, which is true \
                 of the parse and false of the file, and no error is raised anywhere. \
                 Close or delete the delimiter; which one is right depends on the prose \
                 around it."
            ),
        ));
    }
    Ok(out)
}

/// `claim_held_by_live_session` / `claim_held_by_dead_session` / `claim_unresolvable_here` /
/// `claim_without_claimant`: resolves a `status: taken` bug file's `claimed_by` sessionId
/// against this machine's session registries.
///
/// **The check that makes `taken` more than an assertion.** A record claiming a live owner
/// with nothing re-checking it is `issue-clusters:IC-8`, and it fails in the costly
/// direction: it tells a reader to stay off work nobody is doing.
///
/// **Three liveness outcomes, all reported, only two of them defects.**
/// `claim_held_by_live_session` is INFORMATIONAL and says so in its first word — it exists
/// to carry the paste-ready `to:` address, which is how a reader asks the holder rather
/// than guessing. It is declared non-defect in [`Check::is_informational`], so it is
/// excluded from `summary.defects` and from `codescout doctor --fail-on-violations` —
/// otherwise the feature's SUCCESS state fails a gate-shaped command. `claim_held_by_dead_session`'s remedy is a demotion to `investigating` —
/// *not* `open`, because work probably happened and the body records it.
/// `claim_unresolvable_here` is a separate check rather than a flavour of dead: it needs a
/// different fix, and on any second machine EVERY foreign claim lands there, so reporting
/// those as dead would be a confident wrong answer at scale. Per
/// `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md` it names the directories it
/// searched.
///
/// **`claim_without_claimant` is a fourth CHECK, not a fourth liveness bucket.** A `taken`
/// bug with no readable `claimed_by:` names nobody, so it never reaches
/// `SessionRegistry::resolve` at all — the three-outcome contract above is untouched by it.
/// It gets its own name rather than folding into `claim_unresolvable_here` because the two
/// remedies differ: "check the claiming machine" (a live claim, wrong host) versus "add the
/// claiming session's id, or demote to `investigating`" (a locally malformed record) — and
/// this design's organising principle is that outcomes needing different remedies get
/// different names, which is the same reason `claim_unresolvable_here` is not folded into
/// `claim_held_by_dead_session`.
///
/// Reports only; there is no `fix=`. Releasing a claim is a judgement about whether the
/// work stands, which this check cannot make.
///
/// Registry dirs and the process probe are **parameters**, not ambient lookups, so tests
/// need no real sessions. An EMPTY `profile_dirs` is a supported input, not a bug: the
/// caller passes one whenever `home_dir()` yields nothing, and every claim then resolves
/// `claim_unresolvable_here` with a detail naming that condition. Degrading loudly is the
/// point — skipping the scan would make a claim-laden repo look clean.
fn scan_claim_liveness(
    scope: &mut scope::DoctorScope,
    conn: &rusqlite::Connection,
    profile_dirs: &[std::path::PathBuf],
    probe: &dyn crate::librarian::session_registry::ProcProbe,
) -> Result<Vec<Violation>> {
    use crate::librarian::session_registry::{ClaimLiveness, DeadReason, SessionRegistry};

    let rows = scope.documents(
        conn,
        "SELECT id, abs_path FROM artifact \
         WHERE kind = 'bug' AND status = 'taken' \
         ORDER BY abs_path",
        |d| d.kind == "bug" && d.status == "taken",
    )?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }

    let registry = SessionRegistry::load(profile_dirs);

    let mut out = Vec::new();
    for doc in &rows {
        let path = Path::new(&doc.abs_path);
        let Some(content) = scope.read_text(path) else {
            continue;
        };
        let claimed_by = match crate::librarian::frontmatter::parse(&content) {
            Ok((Some(fm), _)) => fm.extra.get("claimed_by").and_then(|v| match v {
                Value::String(s) => Some(s.trim().to_string()),
                Value::Null => None,
                other => Some(other.to_string()),
            }),
            _ => None,
        }
        .filter(|s| !s.is_empty());

        let Some(sid) = claimed_by else {
            // Gated independently of the other three branches below — this scan emits
            // FOUR distinct check names from one row loop, and `ROW_GRAIN_SCOPED_CHECKS`'s
            // own doc comment names exactly this shape as a trap: gating once, at the top
            // of the loop, would read as "one gate, one check" and silently make the other
            // three checks' `admit` calls dead code the moment anyone tried to add them
            // beside it. `scan_augmentation_declared_but_absent` established the two-site
            // precedent this follows; here it is four sites because the branch, not the
            // row, decides which check name applies — a live session, a dead one, an
            // unresolvable-here host, and a claim naming nobody are four different findings
            // about the same row, not one finding reported four ways.
            if !scope.admit_doc("claim_without_claimant", doc) {
                continue;
            }
            out.push(
                doc.violation(
                    "claim_without_claimant",
                    "status is `taken` but no readable `claimed_by:` is set, so the claim names \
                 nobody and nothing can check it. Either add the claiming session's id, or \
                 demote to `investigating`. See the repo's bug template (codescout: \
                 docs/issues/_TEMPLATE.md)."
                        .to_string(),
                ),
            );
            continue;
        };

        match registry.resolve(&sid, probe) {
            ClaimLiveness::Live {
                pid,
                name,
                cwd,
                address,
                ..
            } => {
                let who = name.unwrap_or_else(|| "unnamed".to_string());
                let where_ = cwd.unwrap_or_else(|| "unknown cwd".to_string());
                if !scope.admit_doc("claim_held_by_live_session", doc) {
                    continue;
                }
                out.push(doc.violation(
                    "claim_held_by_live_session",
                    format!(
                        "informational, not a defect: session `{sid}` (pid {pid}, currently \
                         named `{who}`, working in {where_}) holds this bug and is running. \
                         Ask before starting — SendMessage(to: \"{address}\"). Use the id, not \
                         the name: a name is re-minted by compaction, resume, or a restart \
                         under another profile."
                    ),
                ));
            }
            ClaimLiveness::Dead { pid, name, reason } => {
                let why = match reason {
                    DeadReason::SocketAbsent => "its messaging socket is gone",
                    DeadReason::ProcessGone => "no such process is running",
                    DeadReason::PidReused => {
                        "a process with that pid exists but started at a different time, so the \
                         pid was recycled onto a stale row"
                    }
                    DeadReason::StartUnrecorded => {
                        "a process with that pid exists, but the registry row records no \
                         `procStart`, so nothing distinguishes it from an unrelated process \
                         that inherited the pid — liveness is UNDETERMINABLE here, not \
                         disproven, and the claim is reported as unbacked because an \
                         unverifiable claim is worth what an unverified one is worth"
                    }
                };
                let who = name.unwrap_or_else(|| "unnamed".to_string());
                if !scope.admit_doc("claim_held_by_dead_session", doc) {
                    continue;
                }
                out.push(doc.violation(
                    "claim_held_by_dead_session",
                    format!(
                        "status is `taken`, claimed by session `{sid}` (pid {pid}, last known as \
                         `{who}`), but {why} — so the claim is unbacked and every triage query \
                         hands this out as work in progress. Demote to `investigating` (NOT \
                         `open`: work probably happened and the body records it) and clear \
                         `claimed_by`. This is a worklist, not a verdict — the session may have \
                         concluded without updating the record."
                    ),
                ));
            }
            ClaimLiveness::UnresolvableHere { profiles_searched } => {
                // The scope clause is read from the registry's OWN record of what it
                // searched, not recomputed from `profile_dirs` here — one source, so the
                // two can never drift into a report that names a scope nobody looked in.
                //
                // The empty case is the whole reason this is a branch. `profiles_searched`
                // is empty on any host with no `.claude*` directory (a CI runner, a
                // container, a second machine), and the old `({searched})` rendered
                // "… on this machine ()." — an empty parenthetical, in the one check that
                // cites `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md` by
                // name. An unnamed scope is exactly what that ADR forbids.
                let scope_desc = if profiles_searched.is_empty() {
                    "no Claude Code session registries (`<home>/.claude*/sessions`) exist on \
                     this host at all, so NO claim can be resolved here and this row says \
                     nothing whatsoever about this particular claim"
                        .to_string()
                } else {
                    format!(
                        "it appears in none of the session registries on this machine ({})",
                        profiles_searched.join(", ")
                    )
                };
                if !scope.admit_doc("claim_unresolvable_here", doc) {
                    continue;
                }
                out.push(doc.violation(
                    "claim_unresolvable_here",
                    format!(
                        "status is `taken`, claimed by session `{sid}`: {scope_desc}. This is NOT \
                         evidence the claim is dead — a claim made on another host is \
                         unresolvable here by construction. Check on the claiming machine, or \
                         demote to `investigating` if the work has been abandoned."
                    ),
                ));
            }
        }
    }
    Ok(out)
}

fn check_abs_path_must_be_absolute(id: &str, abs_path: &str) -> Option<Violation> {
    // Schema declares `abs_path TEXT NOT NULL UNIQUE` but does not enforce
    // absoluteness. Pre-#66 code paths stored relative strings here in some
    // cases; the doctor catches the wrong-shape rows so they can be migrated
    // (or evicted via reindex) rather than masquerading as `missing_file`
    // false positives (Path::exists resolves them against the caller's cwd).
    //
    // Absolute on the platforms we care about:
    //   - POSIX: leading `/` (also covers the Windows verbatim-prefix form
    //     `//?/C:/...`, which starts with `/`).
    //   - Windows: leading `<drive>:` (`C:`, `D:`, …), bare or verbatim-prefixed
    //     — see `drive_letter_prefix_len`.
    //   - Windows UNC `\\server\share` is allowed in theory but extremely
    //     unusual in our content corpus; if it ever appears the
    //     `backslash_in_abs_path` check catches it first.
    let starts_with_posix_root = abs_path.as_bytes().first() == Some(&b'/');
    let starts_with_drive = crate::util::fs::drive_letter_prefix_len(abs_path).is_some();
    if starts_with_posix_root || starts_with_drive {
        return None;
    }
    Some(Violation::new(
        "abs_path_must_be_absolute",
        Some(id.to_string()),
        abs_path,
        "abs_path is relative — schema requires absolute form (leading '/' or '<drive>:')",
    ))
}

#[cfg(test)]
mod derived_tests;

#[cfg(test)]
mod umbrella_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::upsert as art_upsert;
    use crate::librarian::catalog::Catalog;
    use crate::librarian::preview::row::TestArtifactRowBuilder;
    use crate::librarian::tools::testfixture::opt_in_in_place;
    use crate::librarian::tools::testfixture::{
        git_fixture_with_commit, repo_with_registered_worktree,
    };
    use crate::librarian::tools::TestToolContextBuilder;
    use rusqlite::params;

    pub(super) fn seed_artifact(cat: &Catalog, id: &str, abs_path: &str) {
        cat.conn
            .execute(
                "INSERT INTO artifact \
                 (id, abs_path, kind, status, created_at, updated_at, file_mtime, file_sha256) \
                 VALUES (?1, ?2, 'spec', 'active', 0, 0, 0, '')",
                params![id, abs_path],
            )
            .unwrap();
    }

    /// `scope` was declared in the shared librarian schema with `"default": "project"`
    /// and read by nothing (`33e740960f758b6d`) — `scope="all"` returned a
    /// byte-identical response buffer to `scope="project"` against a derived
    /// expectation of ~805 rows against 169. These three pin the plumbing: a bad
    /// value must be refused rather than swallowed, and the applied scope must be
    /// readable in the response, without which a caller cannot tell a scoped result
    /// from an unscoped one.
    #[tokio::test]
    async fn an_unknown_scope_value_is_refused_rather_than_ignored() {
        let cat = Catalog::open_in_memory().unwrap();
        let ctx = ctx_rooted_at(cat, std::path::Path::new("/tmp/whatever"));
        let err = call(&ctx, json!({ "scope": "galaxy" }))
            .await
            .expect_err("an unknown scope must be an error, not a silent default");
        let msg = err.to_string();
        assert!(
            msg.contains("scope"),
            "the refusal must name the offending param; got: {msg}"
        );
    }

    #[tokio::test]
    async fn the_applied_scope_is_echoed_in_the_response() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let ctx = checkout_ctx(cat, tmp.path());

        let absent = call(&ctx, json!({})).await.unwrap();
        assert_eq!(
            absent["scope"]["applied"], "project",
            "an omitted scope must resolve to project — the librarian's documented \
             default on every listing surface"
        );
        assert_eq!(absent["scope_fallback"], json!(false));

        let explicit = call(&ctx, json!({ "scope": "repo" })).await.unwrap();
        assert_eq!(explicit["scope"]["applied"], "repo");
    }

    #[tokio::test]
    async fn the_audit_block_names_the_host_and_the_unexported_delta() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_artifact(
            &cat,
            "1111111111111111",
            &tmp.path().join("a.md").to_string_lossy(),
        );
        // Task 6: `unexported_count` is now scoped to the current project's
        // repo root — without one, the seeded row's own insert audit row has
        // nothing to be counted against (no scope means no pending count,
        // same degradation as `move_candidates` just above it). Root the
        // fixture at the seeded artifact's own parent directory so it
        // resolves as this repo's row, same as `ctx_rooted_at` elsewhere in
        // this module.
        let ctx = checkout_ctx(cat, tmp.path());
        let v = call(&ctx, json!({})).await.unwrap();
        let audit = &v["catalog_health"]["audit"];
        assert!(audit["host"].is_string(), "{audit}");
        assert!(audit["unexported_rows"].is_number(), "{audit}");
        assert!(
            audit["hint"].as_str().unwrap().contains("export"),
            "an unexported delta a reader cannot act on is decoration: {audit}"
        );
    }
    /// Ruling B (2026-09-09): replaces `scope_all_reports_strictly_more_than_scope_project`,
    /// whose `assert!(a > p)` verified a POPULATION-level property (`summary.total`
    /// under two different scopes) to stand in for a PER-MEMBER claim (this one
    /// foreign row is dropped, and its drop is announced) — vacuous per this repo's
    /// testing law: a population count can move for reasons unrelated to the one row
    /// under test. Per-member on both halves: the foreign row's violation is absent
    /// from `violations`, AND `outside_roots_by_project` names the specific root
    /// that owns it (2026-09-09 review, Critical 1: the original draft of this test
    /// named `row_checks_scoped_by_project` here, which is a different check's map —
    /// this row's only firing check is `abs_path_outside_managed_roots`).
    #[tokio::test]
    async fn project_scope_drops_a_foreign_row_and_announces_the_drop() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("mine");
        // A REAL sibling root under the same tempdir, not a literal
        // `/home/other/...` path — `seed_ledger` writes an actual file to disk,
        // and a bare `seed_artifact` row (no file) would instead trip
        // `missing_file` for the foreign row, which isn't scoped by project at
        // all, masking the one property this test exists to check
        // (`abs_path_outside_managed_roots` being scoped out cleanly).
        let sibling_root = tmp.path().join("sibling-project");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(&cat, "mine", &root.join("docs/mine.md"), "# mine\n");
        seed_ledger(
            &cat,
            "theirs",
            &sibling_root.join("docs/theirs.md"),
            "# theirs\n",
        );
        let ctx = checkout_ctx(cat, &root);

        let out = call(&ctx, json!({})).await.unwrap();

        let foreign_present = out["violations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["path"].as_str().unwrap_or_default().contains("theirs"));
        assert!(
            !foreign_present,
            "the foreign row must not appear as a violation at the default (project) scope: {out:#?}"
        );

        // The foreign row's only firing check is `abs_path_outside_managed_roots` (no
        // frontmatter id declared, so none of the row-grain checks feeding
        // `row_checks_scoped_by_project` fire), and
        // `DoctorScope::admit` refuses it (not `known_elsewhere`, not in scope) — so its
        // drop is announced in `outside_roots_by_project`, that check's own destination,
        // not `row_checks_scoped_by_project` (2026-09-09 review, Critical 1: this
        // per-member assertion is what Ruling B's deletion of the population-level
        // `scope_all_reports_strictly_more_than_scope_project` took with it, and the
        // first fix draft folded the drop into the wrong map instead of restoring it
        // here).
        let outside = out["catalog_health"]["outside_roots_by_project"]
            .as_object()
            .expect("the drop must be announced, not silent");
        let key = outside
            .keys()
            .find(|k| k.contains("sibling-project"))
            .unwrap_or_else(|| panic!("scoped-out root must name the foreign root: {outside:#?}"));
        assert_eq!(outside[key], json!(1));
    }

    /// 2026-09-09 review, round 2, Important: the hint keyed on
    /// `outside_roots_scoped_by_project` used to describe every row in that map as
    /// "belongs to a workspace this machine knows about" — true only for rows
    /// `known_elsewhere` claims, and false for rows `DoctorScope::admit` refuses (which
    /// are, by construction via `scan_artifact_paths`'s `else if`, rows nothing on this
    /// machine claims at all). This fixture fires BOTH reasons in one call: `known`
    /// carries a `commits.git_root` row (claimed elsewhere), `unknown` carries neither
    /// an umbrella membership nor a commits row (scope-refused). Asserts the SHAPE per
    /// this repo's testing law — that two independent hint sentences fire, one per
    /// reason — not the prose of either sentence.
    #[tokio::test]
    async fn outside_roots_hint_names_both_scoped_out_reasons_when_both_fire() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("mine");
        let known_root = tmp.path().join("known-sibling");
        let unknown_root = tmp.path().join("unknown-sibling");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(&cat, "mine", &root.join("docs/mine.md"), "# mine\n");
        seed_ledger(
            &cat,
            "known",
            &known_root.join("docs/known.md"),
            "# known\n",
        );
        seed_ledger(
            &cat,
            "unknown",
            &unknown_root.join("docs/unknown.md"),
            "# unknown\n",
        );
        seed_commit(&cat, "deadbeef", &known_root.to_string_lossy());
        let ctx = checkout_ctx(cat, &root);

        let out = call(&ctx, json!({})).await.unwrap();

        let hint = out["catalog_health"]["hint"]
            .as_str()
            .expect("hint must be a string");
        let mentions = hint.matches("outside-managed-roots row(s)").count();
        assert_eq!(
            mentions, 2,
            "both reasons a row can be scoped out of the outside-roots report — \
             claimed by a known workspace, and outside the active scope — must each get \
             their own hint sentence when both fire in the same report; got {mentions} \
             in: {hint}"
        );

        let outside = out["catalog_health"]["outside_roots_scoped_by_project"]
            .as_object()
            .expect("both drops must still land in the one published map");
        assert!(
            outside.keys().any(|k| k.contains("known-sibling")),
            "the known-elsewhere root must still be named: {outside:#?}"
        );
        assert!(
            outside.keys().any(|k| k.contains("unknown-sibling")),
            "the scope-refused root must still be named: {outside:#?}"
        );
    }

    /// The umbrella guard `resolve_scope` applies to an explicit `all` — confirmed
    /// correct behavior, not something this task changes. Same fixture as the sibling
    /// test above: no umbrella is configured, so widening must be refused rather than
    /// silently reinterpreted as some other scope.
    #[tokio::test]
    async fn an_explicit_all_scope_without_an_umbrella_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("mine");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join("docs/mine.md"), "# mine\n").unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_artifact(&cat, "mine", &root.join("docs/mine.md").to_string_lossy());
        seed_artifact(&cat, "theirs", "/home/other/repo/docs/theirs.md");
        let ctx = ctx_rooted_at(cat, &root);

        let err = call(&ctx, json!({ "scope": "all" })).await.expect_err(
            "scope=\"all\" without a configured umbrella must be refused, not silently widened",
        );
        assert!(
            err.to_string().contains("umbrella"),
            "refusal must name the umbrella requirement: {err}"
        );
    }

    fn seed_commit(cat: &Catalog, hash: &str, git_root: &str) {
        cat.conn
            .execute(
                "INSERT INTO commits (hash, git_root) VALUES (?1, ?2)",
                params![hash, git_root],
            )
            .unwrap();
    }

    #[test]
    fn check_backslash_finds_byte_position() {
        let v = check_backslash("a1", "C:/foo\\bar.md", "backslash_in_abs_path").unwrap();
        assert_eq!(v.check, "backslash_in_abs_path");
        assert_eq!(v.artifact_id.as_deref(), Some("a1"));
        assert_eq!(v.path, "C:/foo\\bar.md");
        assert!(v.detail.contains("position 6"));
    }

    #[test]
    fn check_backslash_skips_clean_path() {
        assert!(check_backslash("a1", "/home/x/foo.md", "backslash_in_abs_path").is_none());
        assert!(check_backslash("a1", "C:/users/x/foo.md", "backslash_in_abs_path").is_none());
    }

    #[test]
    fn check_ads_colon_exempts_drive_prefix() {
        assert!(check_ads_colon("a1", "C:/Users/marius/foo.md").is_none());
        assert!(check_ads_colon("a1", "/home/marius/foo.md").is_none());
    }

    #[test]
    fn check_ads_colon_exempts_verbatim_prefix_drive_colon() {
        // Windows extended-length ("\\?\") path marker, forward-slash form.
        // std::fs::canonicalize on Windows returns paths in this shape; the
        // drive-letter colon here is legitimate, not an ADS selector, even
        // though it sits at byte 5 rather than byte 1.
        assert!(check_ads_colon("a1", "//?/C:/Users/marius/foo.md").is_none());
    }

    #[test]
    fn check_ads_colon_flags_ads_colon_after_verbatim_prefix() {
        let v = check_ads_colon("a1", "//?/C:/Users/marius/foo.txt:stream").unwrap();
        assert_eq!(v.check, "ads_colon_in_abs_path");
        assert!(v.detail.contains("position"));
    }

    #[test]
    fn check_ads_colon_flags_post_drive_colon() {
        let v = check_ads_colon("a1", "C:/foo.txt:stream").unwrap();
        assert_eq!(v.check, "ads_colon_in_abs_path");
        assert!(v.detail.contains("position"));
    }

    #[test]
    fn check_ads_colon_flags_colon_without_drive_prefix() {
        // POSIX path with a literal colon would be exotic but legal; treat
        // as suspicious because on a cross-platform catalog it almost
        // always means corruption.
        let v = check_ads_colon("a1", "/home/foo:bar").unwrap();
        assert_eq!(v.check, "ads_colon_in_abs_path");
    }

    #[test]
    fn check_dotdot_segment_flags_only_segment_dotdot() {
        assert!(check_dotdot_segment("a1", "/home/x/../etc").is_some());
        assert!(check_dotdot_segment("a1", "/home/x/..").is_some());
        assert!(check_dotdot_segment("a1", "..").is_some());
        // Filename with two dots is NOT a path escape — must not flag.
        assert!(check_dotdot_segment("a1", "/home/x/foo..bar.md").is_none());
        assert!(check_dotdot_segment("a1", "/home/x/.hidden").is_none());
    }

    #[test]
    fn check_missing_file_for_obviously_absent_path() {
        let v = check_missing_file("a1", "/nonexistent/path/that/will/never/exist.md").unwrap();
        assert_eq!(v.check, "missing_file");
    }

    /// **The control runs FIRST, and it is the half that makes the positive reading
    /// mean anything** — a check that always fires produces the same second assertion
    /// as one that discriminates.
    #[test]
    fn check_row_behind_file_is_silent_on_agreement_and_fires_on_divergence() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("doc.md");
        std::fs::write(&path, "# original\n").unwrap();
        let abs = path.to_str().unwrap();
        let sha = crate::librarian::util::sha_of_bytes(b"# original\n");

        assert!(
            check_row_behind_file(
                &crate::librarian::read_door::ReadDoor::new(Vec::new()),
                "a1",
                abs,
                &sha
            )
            .is_none(),
            "a row whose stored hash describes the bytes on disk must not be reported"
        );

        // The file moves on; the row does not. This is what a failed catalog upsert
        // leaves behind — and equally what `edit_file`, native `Edit` or a
        // `git checkout` leaves behind, which is why the check is named for the state
        // rather than for either cause.
        std::fs::write(&path, "# edited\n").unwrap();
        let v = check_row_behind_file(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            "a1",
            abs,
            &sha,
        )
        .expect("divergence must be reported");
        assert_eq!(v.check, "row_behind_file");
        assert_eq!(v.artifact_id.as_deref(), Some("a1"));
        assert!(
            !v.detail.contains("run librarian(action=\"reindex\")"),
            "no reindex rewrites an old-catalog row, so the finding must not send the reader \
             to one. Got: {}",
            v.detail
        );
    }

    /// An empty stored hash is not a claim about content, so nothing is behind anything.
    ///
    /// **The companion assertion is what stops this passing for the wrong reason:** the
    /// same file at the same path DOES fire once a real stale hash is supplied, so the
    /// abstention is the empty hash's doing rather than the fixture's inability to fire.
    #[test]
    fn check_row_behind_file_abstains_on_an_empty_stored_hash() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("doc.md");
        std::fs::write(&path, "# content\n").unwrap();
        let abs = path.to_str().unwrap();

        assert!(
            check_row_behind_file(
                &crate::librarian::read_door::ReadDoor::new(Vec::new()),
                "a1",
                abs,
                ""
            )
            .is_none(),
            "a row written by a path that never hashed the file is not BEHIND it"
        );
        assert!(
            check_row_behind_file(
                &crate::librarian::read_door::ReadDoor::new(Vec::new()),
                "a1",
                abs,
                &crate::librarian::util::sha_of_bytes(b"other")
            )
            .is_some(),
            "non-vacuity: this same fixture must be able to fire, or the abstention above \
             is the fixture's doing rather than the empty hash's"
        );
    }

    /// A row whose file is gone belongs to `missing_file`. Reporting it here too would
    /// inflate the count on precisely the rows a reindex cannot help.
    #[test]
    fn check_row_behind_file_leaves_an_absent_file_to_missing_file() {
        let absent = "/nonexistent/path/that/will/never/exist.md";
        assert!(
            check_row_behind_file(
                &crate::librarian::read_door::ReadDoor::new(Vec::new()),
                "a1",
                absent,
                "deadbeefdeadbeef"
            )
            .is_none(),
            "an absent file is not this check's finding"
        );
        // The control: the sibling check DOES own that row, so the silence above is a
        // division of labour rather than a gap nobody covers.
        assert_eq!(
            check_missing_file("a1", absent).unwrap().check,
            "missing_file"
        );
    }

    /// The check must run in the DEFAULT scan and name the diverged row SPECIFICALLY.
    ///
    /// The clean sibling is the control, and the per-member assertion is the one that
    /// discriminates: `by_check == 1` is satisfied both by "reported the right row" and
    /// by "reported some row", so the aggregate alone would stay green on a check that
    /// picked whichever sorted first.
    #[tokio::test]
    async fn doctor_names_the_row_whose_catalog_hash_has_fallen_behind_its_file() {
        fn seed_hashed(
            cat: &Catalog,
            dir: &std::path::Path,
            name: &str,
            written: &str,
            hashed_as: &[u8],
        ) -> String {
            let p = dir.join(name);
            std::fs::write(&p, written).unwrap();
            let abs = p.to_str().unwrap().to_string();
            cat.conn
                .execute(
                    "INSERT INTO artifact \
                     (id, abs_path, kind, status, created_at, updated_at, file_mtime, file_sha256) \
                     VALUES (?1, ?2, 'spec', 'active', 0, 0, 0, ?3)",
                    params![name, &abs, crate::librarian::util::sha_of_bytes(hashed_as)],
                )
                .unwrap();
            abs
        }

        let tmp = tempfile::TempDir::new().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        // Hashed as "old", now holds "new" — the diverged row.
        let stale_abs = seed_hashed(&cat, tmp.path(), "stale.md", "new\n", b"old\n");
        // Stored hash describes exactly what is on disk.
        seed_hashed(&cat, tmp.path(), "clean.md", "same\n", b"same\n");

        let ctx = checkout_ctx(cat, tmp.path());
        let report = call(&ctx, json!({})).await.unwrap();

        assert_eq!(
            report["summary"]["by_check"]["row_behind_file"],
            json!(1),
            "exactly the diverged row, and the check must run in the DEFAULT scan rather \
             than only under fix=. Got: {}",
            report["summary"]["by_check"]
        );

        let fired: Vec<&serde_json::Value> = report["violations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["check"] == "row_behind_file")
            .collect();
        assert_eq!(fired.len(), 1);
        assert_eq!(
            fired[0]["path"].as_str().unwrap(),
            stale_abs,
            "the finding must name the DIVERGED row, not whichever sorted first: {fired:#?}"
        );
    }

    /// The check fires on a resurrected retired object and stays silent on a clean catalog.
    ///
    /// **The control runs FIRST and is the half that makes the positive reading mean
    /// anything.** A check that always fires produces the same second assertion as one that
    /// works; only the freshly-migrated catalog returning empty separates them. That ordering
    /// is deliberate — `docs/trackers/archive/bug-fix-session-log.md:W-139`.
    #[test]
    fn a_resurrected_retired_object_is_reported_and_a_clean_catalog_is_not() {
        let cat = Catalog::open_in_memory().unwrap();

        let clean = scan_retired_objects(&cat.conn).unwrap();
        assert!(
            clean.is_empty(),
            "a freshly migrated catalog has been through every retirement, so nothing should \
         fire; got {clean:?}"
        );

        // Exactly what a pre-`cbbfb7be` binary's `schema.sql` bootstrap does on open: the
        // statement is `CREATE ... IF NOT EXISTS`, so it re-creates what v13 dropped without
        // any error the opening session could see.
        cat.conn
            .execute_batch("CREATE TABLE artifact_vec (id TEXT, embedding BLOB);")
            .unwrap();

        let found = scan_retired_objects(&cat.conn).unwrap();
        assert_eq!(
            found.len(),
            1,
            "one resurrected object should produce exactly one row; got {found:?}"
        );
        assert_eq!(found[0].check, Check::RetiredObjectStillPresent.as_str());
        assert!(
            found[0].artifact_id.is_none(),
            "catalog-grain finding must carry no artifact id — that is the property its EXEMPT \
         entry in every_declared_check_is_scope_gated_or_a_named_exemption rests on"
        );
        assert!(
            found[0].detail.starts_with("informational:"),
            "Check::is_informational's stated bar is that the row's own first word tells a \
         reader it is not a defect; got {:?}",
            found[0].detail
        );
    }

    /// A resurrected object is informational, so `summary.defects` and the CLI exit code do
    /// not move.
    ///
    /// Asserted through the real `defect_count` rather than by re-reading
    /// `Check::is_informational`, because the second form would be a test about its own
    /// re-implementation of the predicate.
    #[test]
    fn a_resurrected_retired_object_does_not_count_as_a_defect() {
        let cat = Catalog::open_in_memory().unwrap();
        cat.conn
            .execute_batch("CREATE TABLE artifact_vec (id TEXT, embedding BLOB);")
            .unwrap();
        let found = scan_retired_objects(&cat.conn).unwrap();
        assert_eq!(
            found.len(),
            1,
            "precondition: the row must exist to be counted"
        );
        assert_eq!(
            defect_count(&found),
            0,
            "mixed binary versions on one catalog are routine on a development checkout and \
         absent on a stable install, so gating on this would exit 1 for exactly the \
         population that has the condition and never for the one that does not"
        );
    }

    /// `RETIREMENTS` names every retirement `DROP` in the migration ladder, and no others.
    ///
    /// **Derived, not eyeballed, and the derivation is the point.** A `DROP` is a RETIREMENT
    /// only when the object does not come back: every other `DROP` here is half of a
    /// rebuild-in-place (`DROP TABLE events` then `ALTER TABLE events_new RENAME TO events`),
    /// where an older binary re-creating the object is a no-op. Grepping for `DROP` alone
    /// would report four objects where one is meant, which is why the list is a literal and
    /// why this test computes the population rather than asking the next author to remember
    /// to append.
    ///
    /// Scoped to the three files that define catalog schema. `commit_tripwire` in
    /// `augmentation.rs` is dropped inside a test fixture, not by a migration, and including
    /// that file would put a test's scratch table into a production invariant.
    #[test]
    fn retirement_list_covers_every_retirement_drop() {
        const SOURCES: &[(&str, &str)] = &[
            ("catalog/mod.rs", include_str!("../catalog/mod.rs")),
            (
                "catalog/migrate_v6.rs",
                include_str!("../catalog/migrate_v6.rs"),
            ),
            ("catalog/schema.sql", include_str!("../catalog/schema.sql")),
        ];

        let mut dropped: std::collections::BTreeSet<String> = Default::default();
        let mut recreated: std::collections::BTreeSet<String> = Default::default();

        for (_label, src) in SOURCES {
            // Two narrowings, each paid for by a RED this test produced on its first run.
            //
            // `#[cfg(test)]` truncation: `catalog/mod.rs` creates `artifact_vec` in test
            // fixtures, so scanning the whole file put the retired table into `recreated`
            // and the derived set came back without it. The population is migration
            // STATEMENTS, not lines in files that happen to contain migrations.
            //
            // Split on the test MODULE, not on any `#[cfg(test)]`: `catalog/mod.rs`'s first
            // `#[cfg(test)]` is an attribute on a test-only helper near the top, and
            // splitting there truncated the entire migration ladder. The aggregate control
            // below stayed green throughout, because `migrate_v6.rs` alone satisfied it — an
            // assertion over the union cannot see that one source contributed nothing, which
            // is why the per-member controls sit beside it now.
            //
            // Comment skipping: `-- DROP TABLE implicitly drops the ... trigger` parsed as
            // a drop of an object named `implicitly`. A comment naming a statement is not
            // the statement, and this parser has no other escape for mention.
            let src = src.split("#[cfg(test)]\nmod tests").next().unwrap_or(src);
            for raw in src.lines() {
                let line = raw.trim();
                if line.starts_with("--") || line.starts_with("//") {
                    continue;
                }
                // `DROP TABLE [IF EXISTS] name` / `DROP TRIGGER [IF EXISTS] name`
                for kw in ["DROP TABLE", "DROP TRIGGER"] {
                    if let Some(rest) = line.find(kw).map(|i| &line[i + kw.len()..]) {
                        let rest = rest.trim_start();
                        let rest = rest.strip_prefix("IF EXISTS").unwrap_or(rest).trim_start();
                        if let Some(name) = rest
                            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                            .find(|s| !s.is_empty())
                        {
                            dropped.insert(name.to_string());
                        }
                    }
                }
                // Anything the same corpus brings back: a rename onto the name, or a create of
                // it. Either makes the drop a rebuild rather than a retirement.
                if let Some(i) = line.find("RENAME TO") {
                    let rest = line[i + "RENAME TO".len()..].trim_start();
                    if let Some(name) = rest
                        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                        .find(|s| !s.is_empty())
                    {
                        recreated.insert(name.to_string());
                    }
                }
                for kw in [
                    "CREATE TABLE",
                    "CREATE TRIGGER",
                    "CREATE VIRTUAL TABLE",
                    "CREATE INDEX",
                    "CREATE UNIQUE INDEX",
                ] {
                    if let Some(rest) = line.find(kw).map(|i| &line[i + kw.len()..]) {
                        let rest = rest.trim_start();
                        let rest = rest
                            .strip_prefix("IF NOT EXISTS")
                            .unwrap_or(rest)
                            .trim_start();
                        if let Some(name) = rest
                            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                            .find(|s| !s.is_empty())
                        {
                            recreated.insert(name.to_string());
                        }
                    }
                }
            }
        }

        // The derivation is only evidence if it SAW something. A parse that silently matched
        // nothing would make the set difference empty and this test green against any list.
        assert!(
            dropped.len() >= 4,
            "the parse found {} DROP targets across the migration sources, which is fewer than \
         the rebuild-in-place drops known to be there (events, artifact, commits, plus the \
         _new temporaries) — the scan is broken, not the ladder",
            dropped.len()
        );
        assert!(
            recreated.contains("events"),
            "positive control: `ALTER TABLE events_new RENAME TO events` must be seen as a \
         re-creation, or every rebuild-in-place would read as a retirement"
        );
        // PER-MEMBER controls, not an aggregate. `dropped.len() >= 4` is satisfied by
        // `migrate_v6.rs` on its own, so it stayed green while a truncation bug hid every
        // statement in `catalog/mod.rs`. One named object per source, so a silent source is
        // a red rather than a smaller number nobody reads.
        assert!(
            dropped.contains("artifact_vec"),
            "the v13 retirement in catalog/mod.rs was not seen — the scan is not reading that \
         source, and the aggregate count above cannot tell you so"
        );
        assert!(
            dropped.contains("artifact"),
            "migrate_v6.rs's table rebuild was not seen — the scan is not reading that source"
        );

        let derived: std::collections::BTreeSet<String> =
            dropped.difference(&recreated).cloned().collect();
        let declared: std::collections::BTreeSet<String> =
            RETIREMENTS.iter().map(|(_, o)| o.to_string()).collect();

        assert_eq!(
            derived, declared,
            "RETIREMENTS disagrees with the migration ladder. A DROP whose object is never \
         re-created is a RETIREMENT and belongs in the list with the schema version that \
         dropped it; anything in the list the ladder no longer drops should come out. Do \
         not silence this by widening the list — read which side moved."
        );
    }

    #[test]
    fn check_abs_path_must_be_absolute_accepts_posix_and_drive() {
        assert!(check_abs_path_must_be_absolute("a1", "/home/x/foo.md").is_none());
        assert!(check_abs_path_must_be_absolute("a1", "/").is_none());
        assert!(check_abs_path_must_be_absolute("a1", "C:/Users/x/foo.md").is_none());
        assert!(check_abs_path_must_be_absolute("a1", "z:/").is_none());
    }

    #[test]
    fn check_abs_path_must_be_absolute_flags_relative() {
        let v = check_abs_path_must_be_absolute("a1", "docs/foo.md").unwrap();
        assert_eq!(v.check, "abs_path_must_be_absolute");
        assert_eq!(v.path, "docs/foo.md");
        assert!(v.detail.contains("relative"));

        // Relative with drive-shape but missing colon at pos 1 — still wrong
        assert!(check_abs_path_must_be_absolute("a1", "Cusers/foo.md").is_some());
        // Empty string is not absolute (no leading slash)
        assert!(check_abs_path_must_be_absolute("a1", "").is_some());
    }

    /// BL-23 / `docs/issues/archive/2026-08-16-a-moved-artifacts-frontmatter-asserts-its-pre-move-id.md`.
    ///
    /// `ec9e63d0` stopped `doc(move)` creating this drift. The population it
    /// left behind was total: all 78 unique `^id:` values in `docs/issues/archive/`
    /// resolved to nothing.
    ///
    /// The three `None` rows are each load-bearing, not padding — they are the ways
    /// a naive implementation over-reports:
    /// a file with **no** `id:` asserts nothing false (and stamping one would newly
    /// subject a prose tracker to the librarian guard); a file with no frontmatter
    /// at all is not an artifact's business; and a **missing** file already has its
    /// own finding in `check_missing_file`, so reporting it twice would inflate the
    /// count on exactly the rows a repair cannot help.
    #[test]
    fn check_frontmatter_id_flags_only_an_id_that_is_present_and_wrong() {
        let tmp = tempfile::tempdir().unwrap();
        let write = |name: &str, body: &str| -> String {
            let p = tmp.path().join(name);
            std::fs::write(&p, body).unwrap();
            crate::util::fs::RepoPath::from_path(&p).into_string()
        };

        let stale = write(
            "stale.md",
            "---\nid: aaaaaaaaaaaaaaaa\nkind: bug\n---\n# x\n",
        );
        let v = check_frontmatter_id_matches_catalog(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            "bbbbbbbbbbbbbbbb",
            &stale,
        )
        .expect("a present-but-wrong id must be flagged");
        assert_eq!(v.check, "frontmatter_id_mismatch");
        assert!(
            v.detail.contains("aaaaaaaaaaaaaaaa") && v.detail.contains("bbbbbbbbbbbbbbbb"),
            "the detail must name both ids so the finding is actionable, got: {}",
            v.detail
        );

        for (label, path) in [
            (
                "id already correct",
                write("ok.md", "---\nid: bbbbbbbbbbbbbbbb\nkind: bug\n---\n# x\n"),
            ),
            (
                "no id — asserts nothing false",
                write("noid.md", "---\nkind: tracker\n---\n# x\n"),
            ),
            ("no frontmatter at all", write("plain.md", "# just a doc\n")),
            (
                "missing file — check_missing_file owns that finding",
                crate::util::fs::RepoPath::from_path(&tmp.path().join("gone.md")).into_string(),
            ),
        ] {
            assert!(
                check_frontmatter_id_matches_catalog(
                    &crate::librarian::read_door::ReadDoor::new(Vec::new()),
                    "bbbbbbbbbbbbbbbb",
                    &path
                )
                .is_none(),
                "{label}: must not be flagged"
            );
        }
    }

    /// The measurement this check exists to make possible.
    ///
    /// Before it, a file saying `active` while its row said `superseded` was invisible to
    /// every query — not merely unfixed but **uncountable**, so no fix to a write path could
    /// report the drift it left behind. Two such fixes shipped that way.
    ///
    /// The three abstentions are asserted rather than trusted, because each is a case where
    /// the naive implementation emits a finding nothing can act on.
    #[test]
    fn check_frontmatter_status_flags_only_a_status_that_is_present_and_differs() {
        let tmp = tempfile::tempdir().unwrap();
        let write = |name: &str, body: &str| -> String {
            let p = tmp.path().join(name);
            std::fs::write(&p, body).unwrap();
            p.to_string_lossy().into_owned()
        };

        // Present and differing — the finding.
        let diverged = write("a.md", "---\nid: aaaa\nstatus: active\n---\nbody\n");
        let v = check_frontmatter_status_matches_catalog(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            "row1",
            &diverged,
            "superseded",
        )
        .expect("a present, differing status must be reported");
        assert_eq!(v.check, "frontmatter_status_mismatch");

        // Agreement is not a finding.
        let agreeing = write("b.md", "---\nid: bbbb\nstatus: superseded\n---\nbody\n");
        assert!(
            check_frontmatter_status_matches_catalog(
                &crate::librarian::read_door::ReadDoor::new(Vec::new()),
                "row2",
                &agreeing,
                "superseded"
            )
            .is_none(),
            "agreement must be silent"
        );

        // No `status:` at all asserts nothing false, and stamping one is a taxonomy
        // decision this check has no standing to make.
        let absent = write("c.md", "---\nid: cccc\nkind: spec\n---\nbody\n");
        assert!(
            check_frontmatter_status_matches_catalog(
                &crate::librarian::read_door::ReadDoor::new(Vec::new()),
                "row3",
                &absent,
                "superseded"
            )
            .is_none(),
            "an absent status declares nothing and must not read as disagreement"
        );

        // A missing file is `check_missing_file`'s finding. Repeating it here would inflate
        // the count on precisely the rows nothing can repair.
        let gone = tmp.path().join("nope.md").to_string_lossy().into_owned();
        assert!(
            check_frontmatter_status_matches_catalog(
                &crate::librarian::read_door::ReadDoor::new(Vec::new()),
                "row4",
                &gone,
                "superseded"
            )
            .is_none(),
            "a missing file belongs to check_missing_file, not to this check"
        );
    }

    /// The detail must name BOTH values, and this is deliberately a separate assertion from
    /// the predicate above.
    ///
    /// A message reading *"the file and the index disagree"* is true, satisfies every
    /// assertion on `v.check`, and still sends the reader to open two surfaces to learn what
    /// each one says. Because this check **reports and never repairs**, its message is the
    /// entire deliverable — a predicate-only suite would leave the half that does the work
    /// untested by construction, which is how a guard comes to fire correctly and help
    /// nobody.
    #[test]
    fn frontmatter_status_mismatch_detail_names_both_sides() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("d.md");
        std::fs::write(&p, "---\nid: dddd\nstatus: open\n---\nbody\n").unwrap();
        let v = check_frontmatter_status_matches_catalog(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            "row5",
            &p.to_string_lossy(),
            "superseded",
        )
        .expect("present and differing");
        assert!(
            v.detail.contains("'open'"),
            "detail must quote the FILE's value; got: {}",
            v.detail
        );
        assert!(
            v.detail.contains("'superseded'"),
            "detail must quote the ROW's value; got: {}",
            v.detail
        );
    }

    /// The check must be **reached** by the default scan, not merely exist.
    ///
    /// The two tests above prove the predicate. Neither says anything about whether
    /// `doctor`'s entry point ever calls it — and a `0` from a check nothing reaches is
    /// byte-identical to a clean corpus, which is the shape of every un-wired guard in this
    /// repo's history.
    ///
    /// Not hypothetical: this check's first live run reported **0** across the whole
    /// catalog, and the only thing separating *"the corpus is clean"* from *"I wired it into
    /// nothing"* was a planted positive. `frontmatter_id_mismatch` read 0 on that same run
    /// too, so the sibling could not serve as the control either.
    ///
    /// The agreeing row is the discriminator: a scan that reported every artifact rather
    /// than only diverged ones would answer 2 here and still look like it worked.
    #[tokio::test]
    async fn frontmatter_status_mismatch_is_reached_by_the_default_scan() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("docs")).unwrap();
        let root = tmp.path().to_string_lossy().into_owned();

        // `seed_artifact` writes rows with status 'active'; the file is what varies.
        let seed_file = |name: &str, status: &str| -> String {
            std::fs::write(
                tmp.path().join("docs").join(name),
                format!("---\nkind: spec\nstatus: {status}\n---\n\n# {name}\n"),
            )
            .unwrap();
            format!("{root}/docs/{name}")
        };

        let cat = Catalog::open_in_memory().unwrap();
        seed_artifact(
            &cat,
            "1111111111111111",
            &seed_file("diverged.md", "superseded"),
        );
        seed_artifact(
            &cat,
            "2222222222222222",
            &seed_file("agreeing.md", "active"),
        );
        let ctx = checkout_ctx(cat, tmp.path());

        let scan = call(&ctx, json!({})).await.unwrap();
        assert_eq!(
            scan["summary"]["by_check"]["frontmatter_status_mismatch"], 1,
            "the check must run in the DEFAULT scan and count ONLY the diverged row. Got: {}",
            scan["summary"]["by_check"]
        );
    }

    /// The discriminating pair the check could not tell apart. Both files declare an
    /// `id:` differing from the catalog row, so both were filed as
    /// `frontmatter_id_mismatch` and both readers were told the same story — *"a move
    /// re-keys the row and this file kept the id it was moved away from"*. True of the
    /// first. **False of the second:** `ADR-{NUMBER}` was never a catalog id, so no move
    /// ever produced it, and a reader following that detail goes hunting for a commit
    /// that does not exist.
    ///
    /// Measured 2026-08-18 on the live catalog: **3 of 6** instances were the second
    /// kind — two ADR/FDR template placeholders and a `meetings-reranker` slug.
    ///
    /// The **quoted** fixture is deliberate, not decoration. `is_librarian_id` strips
    /// matching quotes because a quoted id is 18 characters and once failed a raw length
    /// test, leaving 15 of `docs/trackers/` unguarded (BL-33). Re-deriving the shape test
    /// here with a hand-rolled 16-hex regex would have reintroduced exactly that defect,
    /// so this pins that a quoted-but-stale id still reads as a catalog id.
    #[test]
    fn a_declared_value_that_was_never_a_catalog_id_is_a_different_finding() {
        let tmp = tempfile::tempdir().unwrap();
        let write = |name: &str, body: &str| -> String {
            let p = tmp.path().join(name);
            std::fs::write(&p, body).unwrap();
            crate::util::fs::RepoPath::from_path(&p).into_string()
        };

        let quoted_stale = write(
            "quoted.md",
            "---\nid: 'aaaaaaaaaaaaaaaa'\nkind: bug\n---\n# x\n",
        );
        let v = check_frontmatter_id_matches_catalog(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            "bbbbbbbbbbbbbbbb",
            &quoted_stale,
        )
        .expect("a quoted-but-stale catalog id is still a stale move");
        assert_eq!(
            v.check, "frontmatter_id_mismatch",
            "quoting is a property of the last writer, never of the artifact"
        );

        let placeholder = write(
            "adr-template.md",
            "---\nid: ADR-{NUMBER}\nkind: adr\n---\n# x\n",
        );
        let v = check_frontmatter_id_matches_catalog(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            "bbbbbbbbbbbbbbbb",
            &placeholder,
        )
        .expect("a non-id value still differs from the row and is worth reporting");
        assert_eq!(
            v.check, "frontmatter_id_is_not_a_catalog_id",
            "a template placeholder is not a stale move and must not be filed as one"
        );
        assert!(
            !v.detail.contains("moved away from"),
            "the detail must not assert a move that never happened: {}",
            v.detail
        );
    }

    /// A worktree shadow declares its MAIN twin's id, and that is the overlay working.
    ///
    /// The fixture asserts up front that the two ids actually differ — otherwise the
    /// plain `declared == id` early return would abstain and this test would prove
    /// nothing about the worktree branch at all.
    #[test]
    fn frontmatter_id_mismatch_abstains_for_a_worktree_shadow_declaring_its_main_twin() {
        let (_tmp, main_root, worktree_root) = make_worktree_fixture();
        std::fs::create_dir_all(worktree_root.join("docs")).unwrap();
        let shadow = worktree_root.join("docs/plan.md");
        let twin_id = crate::librarian::ids::artifact_id_from_abs(&main_root.join("docs/plan.md"));
        std::fs::write(
            &shadow,
            format!("---\nid: {twin_id}\nkind: plan\n---\n\n# plan\n"),
        )
        .unwrap();

        let shadow_str = crate::util::fs::RepoPath::from_path(&shadow).into_string();
        let row_id = crate::librarian::ids::artifact_id_from_abs(&shadow);
        assert_ne!(
            row_id, twin_id,
            "fixture guard: if these matched, the plain equality return would abstain and \
             the worktree branch would never execute"
        );

        assert!(
            check_frontmatter_id_matches_catalog(
                &crate::librarian::read_door::ReadDoor::new(Vec::new()),
                &row_id,
                &shadow_str
            )
            .is_none(),
            "a shadow naming its main twin is fork-on-first-write, not a move"
        );
    }

    /// The discriminator. Without it, "abstain for anything inside a worktree" passes the
    /// test above — and would silence genuine post-move drift in every worktree.
    #[test]
    fn frontmatter_id_mismatch_still_fires_for_a_worktree_file_declaring_an_unrelated_id() {
        let (_tmp, _main_root, worktree_root) = make_worktree_fixture();
        std::fs::create_dir_all(worktree_root.join("docs")).unwrap();
        let f = worktree_root.join("docs/plan.md");
        std::fs::write(&f, "---\nid: dead111111111111\nkind: plan\n---\n\n# plan\n").unwrap();
        let f_str = crate::util::fs::RepoPath::from_path(&f).into_string();
        let row_id = crate::librarian::ids::artifact_id_from_abs(&f);

        let v = check_frontmatter_id_matches_catalog(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            &row_id,
            &f_str,
        )
        .expect("being inside a worktree does not excuse an unrelated stale id");
        assert_eq!(v.check, "frontmatter_id_mismatch");
    }

    /// The remedy-text law (CLAUDE.md § Testing Discipline): a suite tests a guard's
    /// PREDICATE and almost never its REMEDY TEXT. `check_frontmatter_id_matches_catalog`'s
    /// `detail` used to assert ONE cause as fact — "a move re-keys the row" — which is false
    /// for a worktree-minted id (bug e4cccc7c8d339988, measured 8 of 8 live instances as
    /// foreign-checkout, zero as an actual move). This does not pin the sentence (reds on
    /// every rewording) — it asserts the SHAPE: the message must still name BOTH candidate
    /// causes, a move and a foreign checkout. That reds exactly on the deletion of either
    /// branch and survives a rewording of both.
    #[test]
    fn frontmatter_id_mismatch_names_both_candidate_causes_not_only_a_move() {
        let (_tmp, _main_root, worktree_root) = make_worktree_fixture();
        std::fs::create_dir_all(worktree_root.join("docs")).unwrap();
        let f = worktree_root.join("docs/plan.md");
        std::fs::write(&f, "---\nid: dead111111111111\nkind: plan\n---\n\n# plan\n").unwrap();
        let f_str = crate::util::fs::RepoPath::from_path(&f).into_string();
        let row_id = crate::librarian::ids::artifact_id_from_abs(&f);

        let v = check_frontmatter_id_matches_catalog(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            &row_id,
            &f_str,
        )
        .expect("a present-but-wrong id must still be flagged");
        let lower = v.detail.to_lowercase();
        assert!(
            lower.contains("move") && lower.contains("checkout"),
            "detail must name BOTH candidate causes (a move, and a foreign checkout/worktree), \
             not assert only one: {}",
            v.detail
        );
    }

    // ---- terminal_status_with_caveat -----------------------------------------------

    /// A bug file on disk plus its catalog row, since the check reads both: SQL narrows
    /// on `kind`/`status`, the caveat itself lives in frontmatter `extra`.
    fn seed_bug(
        cat: &Catalog,
        dir: &std::path::Path,
        name: &str,
        status: &str,
        unverified: Option<&str>,
    ) {
        let caveat = match unverified {
            Some(v) => format!("unverified: \"{v}\"\n"),
            None => String::new(),
        };
        let path = dir.join(format!("{name}.md"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            format!("---\nkind: bug\nstatus: {status}\n{caveat}---\n\n# BUG: {name}\n"),
        )
        .unwrap();
        let row = TestArtifactRowBuilder::new(name)
            .with_abs_path(&path)
            .with_kind("bug")
            .with_status(status)
            .build();
        art_upsert(cat, &row).unwrap();
    }

    /// Seed an artifact whose frontmatter carries `expects_augmentation: <decl>` (omitted
    /// when `None`), optionally with an augmentation row attached.
    fn seed_declared(
        cat: &Catalog,
        dir: &std::path::Path,
        name: &str,
        decl: Option<&str>,
        augmented: bool,
    ) {
        let line = match decl {
            Some(v) => format!("expects_augmentation: {v}\n"),
            None => String::new(),
        };
        let path = dir.join(format!("{name}.md"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            format!("---\nkind: tracker\nstatus: active\n{line}---\n\n# {name}\n"),
        )
        .unwrap();
        let row = TestArtifactRowBuilder::new(name)
            .with_abs_path(&path)
            .with_kind("tracker")
            .build();
        art_upsert(cat, &row).unwrap();
        if augmented {
            crate::librarian::catalog::augmentation::upsert(
                cat,
                &crate::librarian::catalog::augmentation::AugmentationRow {
                    artifact_id: name.to_string(),
                    prompt: "p".to_string(),
                    params: "{}".to_string(),
                    created_at: "2026-01-01T00:00:00.000Z".to_string(),
                    updated_at: "2026-01-01T00:00:00.000Z".to_string(),
                    params_schema: None,
                    append_mode: false,
                    history_cap: None,
                    entry_collection: None,
                },
            )
            .unwrap();
        }
    }

    /// The decoys are the test. An artifact that declares AND has one is the healthy
    /// state; an artifact that declares nothing is the ordinary case and vastly the
    /// commonest — without both, "report every unaugmented artifact" passes, and that is
    /// 4,000-plus findings.
    #[test]
    fn augmentation_declared_but_absent_reports_only_the_declared_and_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_declared(&cat, tmp.path(), "lost", Some("true"), false);
        seed_declared(&cat, tmp.path(), "healthy", Some("true"), true);
        seed_declared(&cat, tmp.path(), "ordinary", None, false);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_augmentation_declared_but_absent(&mut ds, &cat.conn).unwrap();

        assert_eq!(
            v.len(),
            1,
            "only the declared-and-missing artifact may fire: {v:#?}"
        );
        assert_eq!(v[0].artifact_id.as_deref(), Some("lost"));
        assert_eq!(v[0].check, "augmentation_declared_but_absent");
        assert!(
            v[0].detail.contains("reindex"),
            "the detail must say reindex cannot rebuild it — otherwise the reader's first \
             move is the one thing that will not work, and it will report success: {}",
            v[0].detail
        );
    }

    /// A quoting accident must not silently disarm the declaration, `false` must not arm
    /// it, and a value that means nothing must be REPORTED rather than skipped. Three
    /// states, because a truthiness helper that is wrong in any of them produces a gate
    /// whose author believes they are covered.
    ///
    /// Filtered by check name on purpose: the scan emits two, and collecting every
    /// violation regardless would let a finding under one name silently satisfy an
    /// assertion about the other. That is how this test read before the third state
    /// existed, and it is why it failed on a change it should have passed.
    #[test]
    fn augmentation_declaration_reads_yaml_truthiness_three_ways() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_declared(&cat, tmp.path(), "bare", Some("true"), false);
        seed_declared(&cat, tmp.path(), "quoted", Some("\"true\""), false);
        seed_declared(&cat, tmp.path(), "yes", Some("yes"), false);
        seed_declared(&cat, tmp.path(), "off", Some("false"), false);
        seed_declared(&cat, tmp.path(), "empty", Some("\"\""), false);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let all = scan_augmentation_declared_but_absent(&mut ds, &cat.conn).unwrap();
        let by_check = |name: &str| -> std::collections::BTreeSet<String> {
            all.iter()
                .filter(|v| v.check == name)
                .filter_map(|v| v.artifact_id.clone())
                .collect()
        };
        let set = |ids: &[&str]| -> std::collections::BTreeSet<String> {
            ids.iter().map(|s| s.to_string()).collect()
        };

        assert_eq!(
            by_check("augmentation_declared_but_absent"),
            set(&["bare", "quoted", "yes"]),
            "true/\"true\"/yes must arm the declaration; false and \"\" must not"
        );
        assert_eq!(
            by_check("augmentation_declaration_unparseable"),
            set(&["empty"]),
            "an empty value declares nothing while looking like a declaration — report it, \
             the same way validity_unparseable does, rather than skipping the line"
        );
        // `false` is a considered no. It must fire NOTHING — not the absent check, not the
        // unparseable one — or the reader learns to ignore this family of findings.
        assert!(
            !all.iter().any(|v| v.artifact_id.as_deref() == Some("off")),
            "an explicit `false` must produce no finding at all: {:?}",
            all.iter()
                .map(|v| (&v.check, &v.artifact_id))
                .collect::<Vec<_>>()
        );
    }

    /// A declared sidecar that EXISTS is read by writes and `get`; one that does not is a
    /// different problem needing a different machine. The check must not collapse them into
    /// one detail, because the remedy is the discriminator and a reader acts on the remedy.
    ///
    /// Both artifacts here are `augmentation_declared_but_absent` — same check, same
    /// severity, opposite advice. That is the whole point of the split, so the assertions
    /// are on the DETAIL rather than on which check fired.
    #[test]
    fn a_present_sidecar_and_a_missing_one_get_opposite_advice() {
        let tmp = tempfile::tempdir().unwrap();
        // `lookup_git_root` walks up for `.git`, and the sidecar path is repo-relative, so
        // without this marker the recoverable branch cannot resolve and both artifacts
        // would take the same arm — the exact collapse this test exists to forbid.
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        let cat = Catalog::open_in_memory().unwrap();

        seed_declared(
            &cat,
            tmp.path(),
            "has_sidecar",
            Some("docs/augmentations/has_sidecar.yaml"),
            false,
        );
        crate::librarian::augmentation_sidecar::write(
            &tmp.path().join("docs/augmentations/has_sidecar.yaml"),
            &crate::librarian::augmentation_sidecar::AugmentationSidecar {
                schema_version: 1,
                prompt: "recorded".into(),
                entry_collection: Some("rows".into()),
                params_schema: None,
                append_mode: false,
                history_cap: None,
                owner: None,
            },
        )
        .unwrap();

        seed_declared(
            &cat,
            tmp.path(),
            "no_sidecar",
            Some("docs/augmentations/absent.yaml"),
            false,
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let all = scan_augmentation_declared_but_absent(&mut ds, &cat.conn).unwrap();
        let detail = |id: &str| -> String {
            all.iter()
                .find(|v| v.artifact_id.as_deref() == Some(id))
                .unwrap_or_else(|| panic!("{id} must produce a finding"))
                .detail
                .clone()
        };

        let present = detail("has_sidecar");
        assert!(
            present.contains("No `reindex` attaches one"),
            "a present sidecar's detail must say no reindex attaches the row: {present}"
        );
        assert!(
            !present.contains("export_augmentations"),
            "a present sidecar needs no export — pointing at another machine is wrong \
             advice here: {present}"
        );

        let missing = detail("no_sidecar");
        assert!(
            missing.contains("export_augmentations"),
            "with no sidecar the shape lives only on another machine; the detail must say \
             so: {missing}"
        );
        assert!(
            missing.contains("cannot help"),
            "and it must say reindex will NOT fix it, or the reader's first move is the \
             one thing that does nothing and reports success: {missing}"
        );
        assert!(
            missing.contains("author the sidecar file") && !missing.contains("augment={"),
            "the fallback is authoring the sidecar, not a refused augment call: {missing}"
        );
    }

    /// The drift remedy must name the step without which the export it prescribes does
    /// nothing.
    ///
    /// `sidecar_shape_drift` fires ONLY when the sidecar is present — `is_file()` is its
    /// own precondition — and `export_augmentation_sidecars` skips exactly that
    /// population (`declared_already && sidecar_abs.is_file()`). The intersection is
    /// empty, so "re-export it" with no delete step is advice that cannot act on a single
    /// finding this check can emit: it returns `exported: 0` and exits successfully.
    /// `sidecar_unparseable`, emitted by the same scanner for another present-sidecar
    /// case, already says "delete it and re-run".
    ///
    /// **The assertion is on the DELETE instruction, never on the token
    /// `export_augmentations`.** The shipped wrong string contains that token too, so a
    /// presence check on it is monotone under this exact defect and would have passed
    /// throughout — the trap this test exists to avoid, not merely to document.
    #[test]
    fn the_drift_remedy_names_the_delete_step_without_which_the_export_is_a_no_op() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        // `scan_sidecar_shape_drift` resolves the sidecar through `lookup_git_root`, so
        // without this marker the artifact takes the `continue` and reports nothing.
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let cat = Catalog::open_in_memory().unwrap();

        let rel = "docs/augmentations/drifted.yaml";
        seed_declared(&cat, root, "drifted", Some(rel), true);
        // `seed_declared` gives the ROW prompt "p". Committing a different one is the
        // load-bearing detail: it is what makes `drifting_fields` non-empty, and so what
        // makes the check fire at all. Match the two and this test reports nothing.
        let sidecar = root.join(rel);
        std::fs::create_dir_all(sidecar.parent().unwrap()).unwrap();
        crate::librarian::augmentation_sidecar::write(
            &sidecar,
            &crate::librarian::augmentation_sidecar::AugmentationSidecar {
                schema_version: 1,
                prompt: "a superseded shape".into(),
                entry_collection: None,
                params_schema: None,
                append_mode: false,
                history_cap: None,
                owner: None,
            },
        )
        .unwrap();

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let found = scan_sidecar_shape_drift(&cat.conn, &mut ds).unwrap();
        let v = found
            .iter()
            .find(|v| v.artifact_id.as_deref() == Some("drifted"))
            .expect("a committed sidecar disagreeing with its row must be reported");
        assert_eq!(v.check, "sidecar_shape_drift", "{:?}", v.detail);

        assert!(
            v.detail.contains("delete"),
            "the catalog-is-right branch must name the delete step. Without it the \
             prescribed export skips this artifact by its own precondition, reports \
             exported: 0, and exits 0 — a clean no-op the reader reads as \"nothing \
             needed doing\": {}",
            v.detail
        );
    }

    /// The measured reason this check is keyed on a declaration rather than on the body.
    ///
    /// Across 4,195 catalogued artifacts on 2026-08-26, 29 mention `[LIVE]` outside fenced
    /// code and 23 of those carry no augmentation — guides, specs, plans and bug files
    /// describing the mechanism, including this check's own bug file. A body-sniffing gate
    /// is 23 false positives and one true one. This pins the property that matters: prose
    /// about the mechanism, however emphatic, is not a declaration.
    #[test]
    fn a_body_that_merely_describes_live_blocks_is_not_a_declaration() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let path = tmp.path().join("guide.md");
        std::fs::write(
            &path,
            "---\nkind: tracker\nstatus: active\n---\n\n# Guide\n\nAugmented artifacts \
             surface as a `[LIVE]` blockquote in librarian(action=\"context\"); the \
             `[LIVE]` header carries the refresh count. Do not edit the [LIVE] table by \
             hand.\n",
        )
        .unwrap();
        art_upsert(
            &cat,
            &TestArtifactRowBuilder::new("guide")
                .with_abs_path(&path)
                .with_kind("tracker")
                .build(),
        )
        .unwrap();

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_augmentation_declared_but_absent(&mut ds, &cat.conn)
                .unwrap()
                .is_empty(),
            "a doc describing [LIVE] blocks must stay silent — 23 of the 29 real-corpus \
             mentions are exactly this shape"
        );
    }

    /// The population the canonical triage query hides by construction.
    ///
    /// The two decoys are the test: an `open` bug carrying a caveat must NOT fire (the
    /// triage query already reaches it, so reporting it is noise), and a `fixed` bug with
    /// no caveat must NOT fire (that is the ordinary, healthy terminal state). Without
    /// them, "report every bug file" passes.
    #[tokio::test]
    async fn terminal_status_with_caveat_reports_only_terminal_records_that_carry_one() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_bug(
            &cat,
            tmp.path(),
            "caveated",
            "fixed",
            Some("no regression test"),
        );
        seed_bug(
            &cat,
            tmp.path(),
            "still-open",
            "open",
            Some("also caveated"),
        );
        seed_bug(&cat, tmp.path(), "clean", "fixed", None);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_terminal_status_with_caveat(&mut ds, &cat.conn).unwrap();

        assert_eq!(
            v.len(),
            1,
            "only the terminal-AND-caveated record may fire: {v:#?}"
        );
        assert_eq!(v[0].artifact_id.as_deref(), Some("caveated"));
        assert!(
            v[0].detail.contains("no regression test"),
            "the caveat must be quoted, or the reader has to open every file: {}",
            v[0].detail
        );
        assert!(
            v[0].detail.contains("fixed"),
            "and the status, so the reader knows which query missed it: {}",
            v[0].detail
        );
    }

    /// `mitigated` and `wontfix` are terminal too. Naming only `fixed` in the SQL would
    /// silently exempt two thirds of the vocabulary — and `mitigated` is the status of the
    /// record that motivated the whole `unverified:` convention.
    #[tokio::test]
    async fn terminal_status_with_caveat_covers_every_terminal_status() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_bug(&cat, tmp.path(), "a", "fixed", Some("x"));
        seed_bug(&cat, tmp.path(), "b", "mitigated", Some("x"));
        seed_bug(&cat, tmp.path(), "c", "wontfix", Some("x"));

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_terminal_status_with_caveat(&mut ds, &cat.conn).unwrap();
        assert_eq!(v.len(), 3, "all three terminal statuses count: {v:#?}");
    }

    /// The convention says never add the field empty, "because presence is what a query
    /// filters on". A record that does so anyway must read as absent, not as a caveat with
    /// no content — otherwise the report grows entries that say nothing.
    #[tokio::test]
    async fn terminal_status_with_caveat_treats_an_empty_field_as_absent() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_bug(&cat, tmp.path(), "empty", "fixed", Some(""));
        seed_bug(&cat, tmp.path(), "blank", "fixed", Some("   "));

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_terminal_status_with_caveat(&mut ds, &cat.conn)
                .unwrap()
                .is_empty(),
            "an empty or whitespace-only caveat is not a caveat"
        );
    }

    /// A caveat that declares itself discharged stops firing, and keeps its text.
    ///
    /// The end-to-end half of `caveat_is_discharged` — that the marker reaches the scan at
    /// all. Paired with `the_discharge_marker_parser_discriminates`, which pins WHICH strings
    /// count; neither is worth much alone, because this one is satisfied by a matcher that
    /// returns `true` for everything and that one never touches the scan.
    ///
    /// The control is the point: `still-open` carries an ordinary caveat and MUST still
    /// report, or this test would pass against a scan that had stopped looking entirely.
    #[tokio::test]
    async fn terminal_status_with_caveat_is_silent_on_a_discharged_caveat() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_bug(
            &cat,
            tmp.path(),
            "discharged",
            "fixed",
            Some("CLEARED 2026-09-10. Was: the population selector still ignored `scope`."),
        );
        seed_bug(
            &cat,
            tmp.path(),
            "still-open",
            "fixed",
            Some("No regression test covers the corrected row."),
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_terminal_status_with_caveat(&mut ds, &cat.conn).unwrap();
        assert_eq!(
            v.len(),
            1,
            "the discharged record is silent and the ordinary one still reports: {v:#?}"
        );
        assert!(
            v[0].path.contains("still-open"),
            "the surviving finding must be the UNMARKED record, not the marked one: {v:#?}"
        );
    }

    /// Which strings count as a discharge marker, over a fixture with known answers.
    ///
    /// `terminal_status_with_caveat_is_silent_on_a_discharged_caveat` asserts an ABSENCE,
    /// which is monotone under a matcher returning `true` for everything — that matcher
    /// empties the check and passes green. This is what stands against it.
    ///
    /// Every row is a real shape from the 2026-09-12 corpus reading, and the fifth is why the
    /// marker set is discharge VERBS rather than "the caveat was revisited": `MEASURED … AND
    /// WORSE` is an ESCALATION, and silencing it would hide the one record in that population
    /// which got worse rather than better.
    #[test]
    fn the_discharge_marker_parser_discriminates() {
        for (caveat, expected, why) in [
            (
                "CLEARED 2026-09-10. Was: \"…\"",
                true,
                "leading, caps, dated",
            ),
            (
                "REFUTED 2026-08-28, both by measurement",
                true,
                "second verb",
            ),
            ("WITHDRAWN — the premise expired", true, "third verb"),
            (
                "RESOLVED: by the rebuild",
                true,
                "trailing punctuation trimmed",
            ),
            (
                "MEASURED 2026-09-05 AND WORSE THAN THIS RECORD FIRST STATED",
                false,
                "an ESCALATION must never be silenced",
            ),
            (
                "Resolved by measurement, not by a fix from this session",
                false,
                "lowercase is prose, not a declaration",
            ),
            (
                "Liveness caveat CLEARED 2026-08-30 after the rebuild",
                false,
                "not leading — a marker is a declaration and goes first",
            ),
            (
                "resolved the crash by widening the lock",
                false,
                "ordinary prose sharing the field's vocabulary",
            ),
            ("No regression test.", false, "the common unmarked shape"),
            ("", false, "empty is handled upstream but must not panic"),
        ] {
            assert_eq!(
                caveat_is_discharged(caveat),
                expected,
                "{why} — caveat: {caveat:?}"
            );
        }
    }

    /// `STANDING` joins the discharge verbs, and it is a different KIND of discharge: the
    /// doubt was not settled, it is permanent — no test can observe it, no action is planned —
    /// so it is not work, and this check is a worklist. The rows beside it pin that `TRACKED`
    /// is NOT a plain discharge: it silences only through the home lookup in the scan, so the
    /// bare parser must answer `false` for it.
    #[test]
    fn standing_discharges_and_tracked_does_not_on_its_own() {
        for (caveat, expected, why) in [
            (
                "STANDING — flock(2) ignores access mode, so no Linux test can express it",
                true,
                "a permanent limit is not work",
            ),
            (
                "TRACKED 0123456789abcdef — the second half",
                false,
                "a routed residual is silenced by its HOME, never by the word alone",
            ),
            (
                "Standing caveat: no test",
                false,
                "lowercase is prose, not a declaration",
            ),
        ] {
            assert_eq!(caveat_is_discharged(caveat), expected, "{why} — {caveat:?}");
        }
    }

    /// What `TRACKED` names. Three answers, because the scan treats them differently: not a
    /// TRACKED caveat at all; TRACKED with nothing usable after it (reported as malformed);
    /// and TRACKED with a 16-hex artifact id, quoting and trailing punctuation trimmed.
    #[test]
    fn the_tracked_home_parser_discriminates() {
        for (caveat, expected, why) in [
            (
                "TRACKED 0123456789abcdef — rest",
                Some(Some("0123456789abcdef")),
                "bare id",
            ),
            (
                "TRACKED `0123456789abcdef`: rest",
                Some(Some("0123456789abcdef")),
                "quoted id",
            ),
            (
                "TRACKED the work queue",
                Some(None),
                "no id is a malformed routing",
            ),
            ("TRACKED", Some(None), "nothing after the marker"),
            (
                "TRACKED 0123456789ABCDEF",
                Some(None),
                "ids are lowercase hex",
            ),
            (
                "TRACKED 0123456789abcde",
                Some(None),
                "fifteen hex characters is not an id",
            ),
            ("No regression test.", None, "not a TRACKED caveat"),
            ("Work TRACKED 0123456789abcdef", None, "not leading"),
        ] {
            assert_eq!(tracked_home(caveat), expected, "{why} — {caveat:?}");
        }
    }

    /// A `TRACKED` caveat is silent only while its home exists and is not terminal — the
    /// routed residual stays reachable from the home's own status, and the moment the home
    /// closes or vanishes the residual has lost it and this record reports again.
    ///
    /// Four records, one per outcome, so each branch is exercised by an input every other
    /// branch admits: an open home (silent), a closed home, a missing home, a malformed
    /// routing (all three reported). `standing` is the control that the new plain marker
    /// silences through the same scan.
    #[tokio::test]
    async fn terminal_status_with_caveat_honours_a_tracked_home_only_while_it_is_open() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        // Homes. Their ids are their names — seed_bug keys the row on `name`.
        seed_bug(&cat, tmp.path(), "aaaaaaaaaaaaaaaa", "open", None);
        seed_bug(&cat, tmp.path(), "bbbbbbbbbbbbbbbb", "fixed", None);
        seed_bug(
            &cat,
            tmp.path(),
            "r-open-home",
            "fixed",
            Some("TRACKED aaaaaaaaaaaaaaaa — the progress surface"),
        );
        seed_bug(
            &cat,
            tmp.path(),
            "r-closed-home",
            "fixed",
            Some("TRACKED bbbbbbbbbbbbbbbb — the second half"),
        );
        seed_bug(
            &cat,
            tmp.path(),
            "r-no-home",
            "fixed",
            Some("TRACKED cccccccccccccccc — nowhere"),
        );
        seed_bug(
            &cat,
            tmp.path(),
            "r-malformed",
            "fixed",
            Some("TRACKED in the work queue"),
        );
        seed_bug(
            &cat,
            tmp.path(),
            "r-standing",
            "fixed",
            Some("STANDING — no test can observe it"),
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_terminal_status_with_caveat(&mut ds, &cat.conn).unwrap();
        let reported: Vec<&str> = v
            .iter()
            .map(|x| {
                std::path::Path::new(&x.path)
                    .file_stem()
                    .unwrap()
                    .to_str()
                    .unwrap()
            })
            .collect();
        assert_eq!(
            reported,
            vec!["r-closed-home", "r-malformed", "r-no-home"],
            "only the routings whose home is gone, closed or unnamed report: {v:#?}"
        );
        let msg = |stem: &str| {
            v.iter()
                .find(|x| x.path.contains(stem))
                .map(|x| x.detail.clone())
                .unwrap()
        };
        assert!(
            msg("r-closed-home").contains("bbbbbbbbbbbbbbbb")
                && msg("r-closed-home").contains("fixed"),
            "a closed home is named with its status: {}",
            msg("r-closed-home")
        );
        assert!(
            msg("r-no-home").contains("cccccccccccccccc"),
            "a missing home is named: {}",
            msg("r-no-home")
        );
        // The remedy, as SHAPE: a lost home must send the reader somewhere they can act —
        // re-home it, or discharge it — not merely say it is lost.
        for stem in ["r-closed-home", "r-no-home", "r-malformed"] {
            let m = msg(stem);
            assert!(
                m.contains("Re-home") && m.contains("STANDING"),
                "{stem}: the message must name both next moves: {m}"
            );
        }
    }

    /// Archived files are included deliberately: `docs/issues/archive/` is where terminal
    /// records go and nothing re-reads it, so an archived caveat is MORE hidden than a live
    /// one, not less.
    #[tokio::test]
    async fn terminal_status_with_caveat_reaches_an_archived_file() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_bug(
            &cat,
            &tmp.path().join("archive"),
            "archived-one",
            "fixed",
            Some("widened another open bug"),
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_terminal_status_with_caveat(&mut ds, &cat.conn).unwrap();
        assert_eq!(v.len(), 1, "archiving must not silence a caveat: {v:#?}");
        assert!(v[0].path.contains("archive"));
    }

    /// The caveat is prose and routinely non-ASCII (em dashes, arrows). Truncating it by
    /// bytes would panic on a split character; this fixture puts multi-byte characters
    /// exactly where a byte-wise cut would land.
    #[tokio::test]
    async fn a_long_caveat_is_truncated_without_splitting_a_character() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let long: String = "—é→ ".repeat(120);
        seed_bug(&cat, tmp.path(), "verbose", "fixed", Some(&long));

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_terminal_status_with_caveat(&mut ds, &cat.conn).unwrap();
        assert_eq!(v.len(), 1);
        assert!(
            v[0].detail.contains('…'),
            "an over-long caveat is elided rather than dumped whole: {}",
            v[0].detail
        );
    }

    // ---- archived_fix_sha_unresolvable ----------------------------------------------

    fn seed_archived_bug(cat: &Catalog, root: &std::path::Path, name: &str, body: &str) {
        let dir = root.join("docs").join("issues").join("archive");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{name}.md"));
        std::fs::write(
            &path,
            format!("---\nkind: bug\nstatus: fixed\n---\n\n# BUG: {name}\n\n{body}\n"),
        )
        .unwrap();
        let row = TestArtifactRowBuilder::new(name)
            .with_abs_path(&path)
            .with_kind("bug")
            .with_status("fixed")
            .build();
        art_upsert(cat, &row).unwrap();
    }

    fn ctx_rooted_at(cat: Catalog, root: &std::path::Path) -> ToolContext {
        let cp = std::sync::Arc::new(crate::librarian::current_project::CurrentProject {
            abs_path: root.to_path_buf(),
            git_root: root.to_path_buf(),
            main_root: None,
            umbrella: None,
        });
        TestToolContextBuilder::new(cat)
            .with_current_project(cp)
            .build()
    }

    /// A context whose session is the opted-in checkout at `root`
    /// ([`opt_in_in_place`](crate::librarian::tools::testfixture::opt_in_in_place)), reading
    /// derived, in an umbrella that keeps the checkout's old-catalog rows (E6b-R18), so the
    /// row-upkeep checks run on it; its old catalog is `cat`. The doctor tests that seed catalog
    /// rows run on this (E7e-5): `doctor` reads no catalog row of a context with no checkout.
    pub(super) fn checkout_ctx(cat: Catalog, root: &std::path::Path) -> ToolContext {
        opt_in_in_place(root);
        TestToolContextBuilder::new(cat)
            .with_current_project(std::sync::Arc::new(
                crate::librarian::tools::testfixture::plain(root),
            ))
            .with_umbrellas(crate::librarian::tools::testfixture::rows_kept_umbrella(
                root,
            ))
            .build()
    }

    /// The live commit is the control: without it, a check that flagged every declared SHA
    /// would pass.
    #[tokio::test]
    async fn archived_fix_sha_reports_a_dead_pointer_and_carries_the_patch_id_remedy() {
        let (_tmp, root, live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_archived_bug(
            &cat,
            &root,
            "alive",
            &format!(
                "## Fix provenance\n\n- **SHA:** `{}` (experiments-only)\n",
                &live[..8]
            ),
        );
        seed_archived_bug(
            &cat,
            &root,
            "dead",
            "## Fix provenance\n\n- **SHA:** `deadbee` (experiments-only)\n\
             - **patch-id:** `c5128d873990b049ce956c695a3899750d7b3f08`\n",
        );
        let ctx = ctx_rooted_at(cat, &root);

        let (v, health) = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_archived_fix_sha_unresolvable(&ctx, &mut scope, &cat.conn).unwrap()
        };

        assert_eq!(v.len(), 1, "only the dead pointer fires: {v:#?}");
        assert_eq!(v[0].artifact_id.as_deref(), Some("dead"));
        assert!(v[0].detail.contains("deadbee"), "names the dead SHA");
        assert!(
            v[0].detail.contains("c5128d873990b049"),
            "and carries the patch-id, so the remedy travels WITH the finding rather than \
             being looked up afterwards: {}",
            v[0].detail
        );
        assert_eq!(health["scanned"], 2);
        assert_eq!(health["unresolvable"], 1);
    }

    /// A dead pointer with nothing to recover it by is a strictly worse finding, and must
    /// not silently reuse the patch-id wording.
    #[tokio::test]
    async fn a_dead_pointer_with_no_patch_id_says_there_is_no_way_back() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_archived_bug(
            &cat,
            &root,
            "orphan",
            "## Fix provenance\n\n- **SHA:** `deadbee` (experiments-only)\n",
        );
        let ctx = ctx_rooted_at(cat, &root);

        let (v, _) = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_archived_fix_sha_unresolvable(&ctx, &mut scope, &cat.conn).unwrap()
        };
        assert_eq!(v.len(), 1);
        assert!(
            v[0].detail.contains("No patch-id"),
            "the absence must be stated, not glossed: {}",
            v[0].detail
        );
    }

    /// The design decision, pinned. Freeform prose naming commits is SKIPPED, not swept.
    ///
    /// Both decoys are real shapes from `docs/issues/archive/`: a reproduction commit, and
    /// a suspect the file explicitly exonerates. Sweeping hex would report each as a dead
    /// fix SHA — a confident wrong answer about a commit that was never the fix.
    #[tokio::test]
    async fn archived_fix_sha_skips_freeform_prose_instead_of_sweeping_it_for_hex() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_archived_bug(
            &cat,
            &root,
            "prose",
            "Added `src/bug032_repro.rs` (commit `a45f1bd7`).\n\n\
             Suspected the recent refactor `12707fe`.\n\n\
             1. **Refactor 12707fe is INNOCENT.** Diff confirms it.\n",
        );
        let ctx = ctx_rooted_at(cat, &root);

        let (v, health) = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_archived_fix_sha_unresolvable(&ctx, &mut scope, &cat.conn).unwrap()
        };

        assert!(
            v.is_empty(),
            "a reproduction commit and an exonerated suspect are not dead fix SHAs: {v:#?}"
        );
        assert_eq!(health["scanned"], 0);
        assert_eq!(
            health["skipped_no_structured_pointer"], 1,
            "and the skip must be COUNTED — a clean result over a fraction of the corpus \
             read as full coverage is the failure this module keeps guarding against"
        );
    }

    /// A SHA is only meaningful inside the repo that minted it. Resolving one against a
    /// sibling repo would report every declared pointer dead at once.
    #[tokio::test]
    async fn archived_fix_sha_ignores_rows_outside_the_active_repo() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let (_other_tmp, other_root, _) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_archived_bug(
            &cat,
            &other_root,
            "elsewhere",
            "## Fix provenance\n\n- **SHA:** `deadbee` (experiments-only)\n",
        );
        let ctx = ctx_rooted_at(cat, &root);

        // Scope::All would admit the other repo's row too, defeating the very
        // exclusion this test exists to check — this needs a REAL project scope
        // tied to ctx's own root so the other repo's bug is refused, not admitted.
        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let (v, health) = {
            let cat = ctx.catalog.lock();
            scan_archived_fix_sha_unresolvable(&ctx, &mut ds, &cat.conn).unwrap()
        };
        assert!(
            v.is_empty(),
            "another repo's SHA is not ours to resolve: {v:#?}"
        );
        assert_eq!(health["scanned"], 0);
        let scoped_out = ds
            .scoped_out()
            .get("archived_fix_sha_unresolvable")
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            scoped_out.values().sum::<usize>(),
            1,
            "the other repo's row must be COUNTED as scoped out, not silently dropped: \
             {scoped_out:?}"
        );
    }

    /// A `<repo>:<sha>` pointer names a commit in a SIBLING repo, and this check is
    /// deliberately scoped to one. Resolving it locally asks git for *the object at path
    /// `<sha>` inside a tree-ish named `<repo>`*, which fails — so a perfectly good pointer
    /// was reported dead, together with a patch-id remedy that cannot work across repos.
    ///
    /// The genuinely dead LOCAL pointer is the control: without it, "skip everything"
    /// passes and the check is silently disabled.
    /// docs/issues/archive/2026-08-26-doctor-reports-a-cross-repo-fix-sha-as-dead.md
    #[tokio::test]
    async fn a_cross_repo_prefixed_pointer_is_skipped_rather_than_reported_dead() {
        let (_tmp, root, live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_archived_bug(
            &cat,
            &root,
            "cross-repo",
            "## Fix provenance\n\n- **SHA:** `codescout-companion:b8ffa8b`\n\
             - **patch-id:** not computable from this repo (fix lives in codescout-companion)\n",
        );
        seed_archived_bug(
            &cat,
            &root,
            "local-alive",
            &format!("## Fix provenance\n\n- **SHA:** `{}`\n", &live[..8]),
        );
        seed_archived_bug(
            &cat,
            &root,
            "local-dead",
            "## Fix provenance\n\n- **SHA:** `deadbee`\n",
        );
        let ctx = ctx_rooted_at(cat, &root);

        let (v, health) = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_archived_fix_sha_unresolvable(&ctx, &mut scope, &cat.conn).unwrap()
        };

        let fired: Vec<&str> = v.iter().filter_map(|x| x.artifact_id.as_deref()).collect();
        assert_eq!(
            fired,
            vec!["local-dead"],
            "only the dead LOCAL pointer may fire — a cross-repo one is unresolvable here by \
             construction, not rotted: {v:#?}"
        );
        assert_eq!(
            health["skipped_cross_repo_pointer"], 1,
            "the skip must be counted, or a clean result reads as 'every declared fix \
             resolves' when one of them was never checked: {health}"
        );
    }

    // ---- terminal_status_without_fix_anchor -----------------------------------------

    /// A live (non-archived) bug file plus its catalog row. Distinct from
    /// [`seed_archived_bug`] precisely because path is what this check partitions on.
    fn seed_live_bug(
        cat: &Catalog,
        root: &std::path::Path,
        name: &str,
        status: &str,
        extra_fm: &str,
        body: &str,
    ) {
        let dir = root.join("docs").join("issues");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{name}.md"));
        std::fs::write(
            &path,
            format!("---\nkind: bug\nstatus: {status}\n{extra_fm}---\n\n# BUG: {name}\n\n{body}\n"),
        )
        .unwrap();
        let row = TestArtifactRowBuilder::new(name)
            .with_abs_path(&path)
            .with_kind("bug")
            .with_status(status)
            .build();
        art_upsert(cat, &row).unwrap();
    }

    /// The anchored file is the control: without it a check that fired on every terminal
    /// record would pass this test.
    #[tokio::test]
    async fn terminal_status_without_fix_anchor_fires_only_where_no_pointer_is_declared() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "bare",
            "fixed",
            "",
            "Nothing here names a commit.",
        );
        seed_live_bug(
            &cat,
            &root,
            "anchored",
            "fixed",
            "",
            "## Fix provenance\n\n- **SHA:** `abc1234`\n- **patch-id:** `deadbeefcafe`\n",
        );
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_terminal_status_without_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert_eq!(v.len(), 1, "only the unanchored record fires: {v:#?}");
        assert_eq!(v[0].artifact_id.as_deref(), Some("bare"));
    }

    /// The misleading case, and the reason this check says more than "no SHA found".
    ///
    /// The fixture is the real shape measured 2026-08-19: the only hash in the file is the
    /// commit the bug was OBSERVED at, sitting in an Environment line. A reader scanning for
    /// provenance finds it and stops.
    #[tokio::test]
    async fn terminal_status_without_fix_anchor_names_the_hash_that_makes_it_read_as_anchored() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "decoy",
            "fixed",
            "",
            "## Environment\n\ncodescout at `6ce49487` (experiments), rust-analyzer pinned.\n",
        );
        seed_live_bug(&cat, &root, "silent", "fixed", "", "No hashes at all.\n");
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_terminal_status_without_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert_eq!(v.len(), 2);
        let decoy = v.iter().find(|x| x.path.contains("decoy")).unwrap();
        let silent = v.iter().find(|x| x.path.contains("silent")).unwrap();
        assert!(
            decoy.detail.contains("6ce49487") && decoy.detail.contains("READS as anchored"),
            "the decoy hash must be named, and named as a decoy: {}",
            decoy.detail
        );
        assert!(
            !silent.detail.contains("READS as anchored"),
            "a file with no hashes is plainly unanchored and must NOT borrow the stronger \
             wording — the two findings differ in what a reader should do: {}",
            silent.detail
        );
    }
    /// Regression for
    /// `docs/issues/archive/2026-09-13-fix-anchor-check-reports-absent-when-it-means-unparseable.md`.
    ///
    /// A record carrying `## Fix provenance` verbatim, at `##` level, preceded by a blank line,
    /// with BOTH correct hashes written as a sentence, was told *"no `## Fix provenance` pointer
    /// is declared"* — a flat contradiction of the file its author was looking at. Measured on
    /// the real record it happened to: three repair attempts, the check's own count 1 → 1 → 1 →
    /// 0, and only the third (bullets) cleared it.
    ///
    /// **Asserting that the check FIRES is not the discriminating test, and that is the trap
    /// this fixture exists to avoid.** It fires on the prose file in BOTH worlds — before and
    /// after this fix — because prose still parses to nothing and the record still owes an
    /// anchor. What changed is which of the two states the message names, so a test counting
    /// findings is monotone under the defect and passes either way. The bug file's own § Tests
    /// added says exactly this; the assertions below are on message content for that reason.
    ///
    /// The no-section record is the control: without it, a message that said "unparseable"
    /// unconditionally would satisfy every assertion here.
    #[tokio::test]
    async fn terminal_status_without_fix_anchor_distinguishes_unparseable_from_absent() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "prose",
            "fixed",
            "",
            "## Fix provenance\n\nFixed on `experiments` — SHA `344aff6e2e28`, patch-id \
             `2ab7a09a05ea`.\n",
        );
        seed_live_bug(
            &cat,
            &root,
            "absent",
            "fixed",
            "",
            "Nothing here names a commit.\n",
        );
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_terminal_status_without_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert_eq!(v.len(), 2, "both records still owe an anchor: {v:#?}");
        let prose = v.iter().find(|x| x.path.contains("prose")).unwrap();
        let absent = v.iter().find(|x| x.path.contains("absent")).unwrap();

        assert!(
            prose.detail.contains("IS present"),
            "a written-but-unparsed section must be named as written, not reported absent: {}",
            prose.detail
        );
        assert!(
            !prose
                .detail
                .contains("no `## Fix provenance` pointer is declared"),
            "the absence sentence contradicts the section the author is looking straight at: {}",
            prose.detail
        );
        assert!(
            absent
                .detail
                .contains("no `## Fix provenance` pointer is declared"),
            "a record with no section must still get the absence message — the two branches \
             send a reader to different edits: {}",
            absent.detail
        );
        // The decoy sentence asserts the hashes are probably the commit the bug was OBSERVED
        // at. That is measured and right for the absent case, and WRONG here, where a
        // provenance section exists and its hashes are most likely the real fix, merely
        // unparsed. Attaching a cause that does not apply is the confident wrong answer this
        // module refuses to give elsewhere.
        assert!(
            !prose.detail.contains("OBSERVED at"),
            "the decoy explanation must not ride along on the unparseable branch: {}",
            prose.detail
        );
    }

    /// 297 of 355 archived files declare no pointer. Reporting them would bury the 9 live
    /// records where the remedy is still owed, against records the guide calls stale
    /// instructions rather than debt.
    #[tokio::test]
    async fn terminal_status_without_fix_anchor_leaves_archived_records_alone() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_archived_bug(&cat, &root, "old", "No provenance section anywhere.");
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_terminal_status_without_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert!(v.is_empty(), "archived records are out of scope: {v:#?}");
    }

    /// Without a way to say "this mitigation had no commit", the check nags those records
    /// forever and gets silenced wholesale. An EMPTY declaration is absent, matching
    /// `unverified:` — presence is what a query reads.
    #[tokio::test]
    async fn terminal_status_without_fix_anchor_is_discharged_by_a_non_empty_declaration() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "declared",
            "mitigated",
            "no_fix_commit: \"mitigation was a doc note; nothing was committed\"\n",
            "body",
        );
        seed_live_bug(
            &cat,
            &root,
            "hollow",
            "mitigated",
            "no_fix_commit: \"\"\n",
            "body",
        );
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_terminal_status_without_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert_eq!(v.len(), 1, "only the empty declaration still owes: {v:#?}");
        assert_eq!(v[0].artifact_id.as_deref(), Some("hollow"));
    }

    /// `wontfix` means nothing was fixed, so there is no commit to point at. Including it
    /// would make the check demand an anchor that cannot exist.
    #[tokio::test]
    async fn terminal_status_without_fix_anchor_ignores_wontfix() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(&cat, &root, "declined", "wontfix", "", "Not doing this.");
        seed_live_bug(&cat, &root, "done", "mitigated", "", "Mitigated somehow.");
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_terminal_status_without_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert_eq!(v.len(), 1, "wontfix owes no anchor: {v:#?}");
        assert_eq!(v[0].artifact_id.as_deref(), Some("done"));
    }
    #[tokio::test]
    async fn terminal_status_without_fix_anchor_does_not_report_a_row_under_a_sibling_root() {
        // Mirrors `conditional_past_due_does_not_report_a_row_under_a_sibling_root`: a
        // real `Scope::Project` must refuse a row outside the active project's root and
        // COUNT the refusal under this check's own name, not silently drop it.
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling_root).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &sibling_root,
            "bare",
            "fixed",
            "",
            "Nothing here names a commit.",
        );
        let ctx = ctx_rooted_at(cat, &active_root);

        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let v = {
            let cat = ctx.catalog.lock();
            scan_terminal_status_without_fix_anchor(&mut ds, &cat.conn).unwrap()
        };
        assert!(
            v.is_empty(),
            "the sibling-root row must not be reported: {v:#?}"
        );
        let scoped_out = ds
            .scoped_out()
            .get("terminal_status_without_fix_anchor")
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            scoped_out.values().sum::<usize>(),
            1,
            "the sibling-root row must be COUNTED as scoped out, not silently dropped: \
             {scoped_out:?}"
        );
    }

    // ---- fix_anchor_missing_patch_id (and the fence escape of its sibling) -------------

    /// `(check, artifact_id)` for every finding `scan_terminal_status_without_fix_anchor`
    /// emits over `ctx`, sorted. Pairs rather than ids alone, because the property under test
    /// is WHICH check names a record: a SHA-only record must be reported under its own name,
    /// and must not be folded into the absent-anchor check or silently discharged.
    fn terminal_anchor_findings(ctx: &ToolContext) -> Vec<(String, String)> {
        let cat = ctx.catalog.lock();
        let mut scope =
            scope::DoctorScope::new(super::super::scope::Scope::All, ctx, &cat.conn).unwrap();
        let mut found: Vec<(String, String)> =
            scan_terminal_status_without_fix_anchor(&mut scope, &cat.conn)
                .unwrap()
                .into_iter()
                .map(|v| (v.check, v.artifact_id.unwrap()))
                .collect();
        found.sort();
        found
    }

    /// Regression for
    /// `docs/issues/archive/2026-09-20-the-fix-anchor-check-accepts-a-sha-with-no-patch-id.md`.
    ///
    /// A record declaring `- **SHA:**` and no patch-id was discharged by `is_empty()` on the
    /// pointer list, though the SHA is the half that dies at rebase. It must now be reported —
    /// under ITS OWN check name, so the absent-anchor check's population does not move.
    ///
    /// Every other seed is a control that a single-sided implementation fails: `pair` (both
    /// bullets) must stay silent, or an always-fire check passes; `bare` (no pointer) must
    /// keep the OLD name, or folding both states under the new name passes; `declared-none`
    /// (SHA only, plus a non-empty `no_fix_commit`) must stay silent, or a check that ignored
    /// the escape passes; `same-line` is the exact shape the bug was measured on — both labels
    /// on one bullet, which the line-start parser reads as a SHA with no patch-id.
    #[tokio::test]
    async fn a_sha_with_no_patch_id_is_reported_under_its_own_check_name() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "sha-only",
            "fixed",
            "",
            "## Fix provenance\n\n- **SHA:** `abc1234` (`experiments`)\n",
        );
        seed_live_bug(
            &cat,
            &root,
            "same-line",
            "mitigated",
            "",
            "## Fix provenance\n\n- **SHA:** `737a29fe` — what it did. **patch-id:** \
             `79c64ff0427f983feb6898e438a23910adc5768f`\n",
        );
        seed_live_bug(
            &cat,
            &root,
            "empty-patch-id",
            "fixed",
            "",
            "## Fix provenance\n\n- **SHA:** `abc1234`\n- **patch-id:** ``\n",
        );
        seed_live_bug(
            &cat,
            &root,
            "pair",
            "fixed",
            "",
            "## Fix provenance\n\n- **SHA:** `abc1234`\n- **patch-id:** `deadbeefcafe`\n",
        );
        seed_live_bug(
            &cat,
            &root,
            "bare",
            "fixed",
            "",
            "Nothing here names a commit.",
        );
        seed_live_bug(
            &cat,
            &root,
            "declared-none",
            "fixed",
            "no_fix_commit: \"doc note; nothing was committed\"\n",
            "## Fix provenance\n\n- **SHA:** `abc1234`\n",
        );
        let ctx = ctx_rooted_at(cat, &root);

        let found = terminal_anchor_findings(&ctx);
        let want = |check: &str, id: &str| (check.to_string(), id.to_string());
        assert_eq!(
            found,
            vec![
                want("fix_anchor_missing_patch_id", "empty-patch-id"),
                want("fix_anchor_missing_patch_id", "same-line"),
                want("fix_anchor_missing_patch_id", "sha-only"),
                want("terminal_status_without_fix_anchor", "bare"),
            ],
            "a SHA with no (non-empty) patch-id owes the pair under its own name; the pair, \
             and a stated `no_fix_commit`, owe nothing; a record with no pointer keeps the \
             old name"
        );
    }

    /// The detail text is the only place the author learns what shape is owed, and the
    /// same-line shape is the one the bug was measured on. Pin that the text names the
    /// consequence and the two-bullet remedy, and says the SHA half is the one that orphans.
    #[tokio::test]
    async fn the_missing_patch_id_finding_names_the_consequence_and_the_remedy() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "sha-only",
            "fixed",
            "",
            "## Fix provenance\n\n- **SHA:** `abc1234`\n",
        );
        let ctx = ctx_rooted_at(cat, &root);
        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_terminal_status_without_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert_eq!(v.len(), 1, "{v:#?}");
        assert_eq!(v[0].check, "fix_anchor_missing_patch_id");
        for needle in ["orphans", "patch-id", "git patch-id --stable", "own bullet"] {
            assert!(
                v[0].detail.contains(needle),
                "detail must contain `{needle}`: {}",
                v[0].detail
            );
        }
    }

    /// The new name is scope-gated like its sibling, so a row under a sibling root is COUNTED
    /// as scoped out under the NEW name rather than reported or silently dropped.
    #[tokio::test]
    async fn fix_anchor_missing_patch_id_does_not_report_a_row_under_a_sibling_root() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling_root).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &sibling_root,
            "sha-only",
            "fixed",
            "",
            "## Fix provenance\n\n- **SHA:** `abc1234`\n",
        );
        let ctx = ctx_rooted_at(cat, &active_root);

        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let v = {
            let cat = ctx.catalog.lock();
            scan_terminal_status_without_fix_anchor(&mut ds, &cat.conn).unwrap()
        };
        assert!(
            v.is_empty(),
            "the sibling-root row must not be reported: {v:#?}"
        );
        let scoped_out = ds
            .scoped_out()
            .get("fix_anchor_missing_patch_id")
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            scoped_out.values().sum::<usize>(),
            1,
            "the refusal must be counted under the new check's own name: {scoped_out:?}"
        );
    }

    /// The fence escape of `terminal_status_without_fix_anchor`, which
    /// `docs/issues/archive/2026-09-13-fix-anchor-check-reads-a-cited-patch-id-as-a-claim.md`
    /// records as untested: a regression in the fence skip would break the check silently.
    ///
    /// A worked example of the provenance block inside a fence is a quotation, not a claim, so
    /// a record whose ONLY pair is fenced still owes an anchor. The `unfenced` seed carries the
    /// identical block outside a fence and must stay silent — without it, a check that fired on
    /// every record mentioning a pair in any form would pass.
    #[tokio::test]
    async fn terminal_status_without_fix_anchor_does_not_read_a_fenced_pair_as_a_declaration() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "fenced",
            "fixed",
            "",
            "## Fix provenance\n\n```\n- **SHA:** `abc1234`\n- **patch-id:** `deadbeefcafe`\n```\n",
        );
        seed_live_bug(
            &cat,
            &root,
            "unfenced",
            "fixed",
            "",
            "## Fix provenance\n\n- **SHA:** `abc1234`\n- **patch-id:** `deadbeefcafe`\n",
        );
        let ctx = ctx_rooted_at(cat, &root);

        let found = terminal_anchor_findings(&ctx);
        assert_eq!(
            found,
            vec![(
                "terminal_status_without_fix_anchor".to_string(),
                "fenced".to_string()
            )],
            "a fenced pair is a quotation: the record owes an anchor, and owes the whole one \
             (no pointer at all), not just a patch-id"
        );
    }

    // ---- non_terminal_status_with_fix_anchor ------------------------------------------

    /// The patch-id used across these fixtures. Real shape: 40 hex digits, as
    /// `git patch-id --stable` emits. Its LENGTH is no longer load-bearing to the check —
    /// [`structured_fix_pointers`] reads the bullet, not the value — but a realistic value is
    /// what keeps these fixtures readable as the thing the corpus actually writes.
    const FIXTURE_PATCH_ID: &str = "2ae27c8a135edae59191b0b840b90956bb97ca6d";

    /// The ONE shape that declares a fix anchor: two labelled bullets, outside any fence.
    ///
    /// **Every fixture in this block builds its declaration from here rather than writing
    /// prose, and that is load-bearing.** Since 2026-09-20 the check reads
    /// [`structured_fix_pointers`] alone, so a prose fixture — `patch-id \`<40-hex>\`` in a
    /// sentence — can no longer make it fire. A sibling test left on a prose fixture would go
    /// on asserting `v.is_empty()` against a check that is now silent on that input for a
    /// reason the test never names: green, inert, and reading as coverage.
    /// `CLAUDE.md` § *Testing Discipline*, "annotate an inert fixture as inert".
    fn declared_fix_provenance() -> String {
        format!(
            "## Fix provenance\n\n- **SHA:** `655c0b6f` (`experiments`)\n\
             - **patch-id:** `{FIXTURE_PATCH_ID}`\n"
        )
    }

    #[tokio::test]
    /// An `open` record that DECLARES one fires; an `open` record without one does not.
    /// The second seed is the control: a check that fired on every open record would pass this
    /// test without it.
    async fn non_terminal_status_with_fix_anchor_fires_only_where_an_anchor_is_declared() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "anchored",
            "open",
            "",
            &declared_fix_provenance(),
        );
        seed_live_bug(
            &cat,
            &root,
            "bare",
            "open",
            "",
            "## Fix\n\nStill investigating.",
        );
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_non_terminal_status_with_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert_eq!(v.len(), 1, "only the anchored open record fires: {v:#?}");
        assert_eq!(v[0].artifact_id.as_deref(), Some("anchored"));
        assert!(
            v[0].detail.contains(FIXTURE_PATCH_ID),
            "the finding must NAME the declared anchor, or the reader cannot check whether it \
             is this record's own: {}",
            v[0].detail
        );
    }

    #[tokio::test]
    /// The whole point of the check: a record that declares an anchor AND says so in its status
    /// is correctly labelled and must stay silent. Without this, the check would be a report of
    /// "every closed bug", which is the opposite of the defect.
    ///
    /// The fixture must be a real DECLARATION — the same one the positive test fires on —
    /// because a prose fixture would satisfy `is_empty()` for the wrong reason and stop
    /// discriminating status from grammar.
    async fn non_terminal_status_with_fix_anchor_is_silent_on_a_correctly_labelled_record() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        for status in ["fixed", "mitigated", "wontfix"] {
            seed_live_bug(&cat, &root, status, status, "", &declared_fix_provenance());
        }
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_non_terminal_status_with_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert!(
            v.is_empty(),
            "terminal records are not this check's subject: {v:#?}"
        );
    }

    #[tokio::test]
    /// **The regression test for the defect this grammar exists to close.** A record that CITES
    /// a neighbour's patch-id — in prose, as a reference — was read as declaring its own fix
    /// anchor, because both uses are the same 40-hex token and the namespace had no escape for
    /// *mention*. `docs/issues/archive/2026-09-01-two-correct-pre-commit-guards-have-an-empty-intersection.md`
    /// was reported as fixed-but-mislabelled on every clause while being correctly open, and the
    /// only available silence was an `unverified:` asserting something untrue.
    /// docs/issues/archive/2026-09-13-fix-anchor-check-reads-a-cited-patch-id-as-a-claim.md
    ///
    /// **The first four seeds are ABSENCE assertions, monotone under removal of the check** —
    /// delete the whole scan and they still pass, because a dead check produces exactly the
    /// silence they assert. `anchored` is the pairing that makes them mean something: it
    /// declares its own anchor in the bullet shape and MUST fire, so a scan that went silent
    /// everywhere reds here. Neither half is a test without the other.
    ///
    /// The `wrapped` seed also retires
    /// `docs/issues/archive/2026-09-02-declared-patch-ids-per-line-scan-misses-a-wrapped-value.md`
    /// for this check: a prose patch-id that wrapped across two lines used to be a MISSED
    /// declaration, and is now simply a mention like any other prose. The wrap hazard cannot
    /// recur in the bullet grammar, where label and value share one short list item. The
    /// `fenced` seed keeps that file's other half (E2) live — a worked example is a quotation,
    /// which is the escape an author uses to show the shape without claiming it.
    async fn non_terminal_status_with_fix_anchor_reads_a_cited_patch_id_as_a_mention_not_a_claim() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        // The live-corpus shape, verbatim in structure: a neighbour's fix anchor cited inside
        // this record's own `## Fix` section, next to the artifact id it belongs to.
        seed_live_bug(
            &cat,
            &root,
            "cites-a-neighbour",
            "open",
            "",
            &format!(
                "## Fix\n\nNot designed. Superseded in part by `d5af3d3ceff1d08c`, fixed at \
                 `74b9cc67`, patch-id `{FIXTURE_PATCH_ID}`.\n"
            ),
        );
        // The same citation, wrapped — the shape that used to be a missed DECLARATION.
        seed_live_bug(
            &cat,
            &root,
            "wrapped",
            "open",
            "",
            &format!("## Fix\n\nSuperseded at `74b9cc67`, patch-id\n`{FIXTURE_PATCH_ID}`.\n"),
        );
        // A full 40-hex commit SHA, unlabelled — the decoy the sibling documents.
        seed_live_bug(
            &cat,
            &root,
            "decoy",
            "open",
            "",
            "## Fix\n\nObserved at `655c0b6f6794be223f85fbad8360cd3002cc13d3` on experiments.\n",
        );
        // The declaration shape inside a fence: a worked example teaching it, not a claim.
        seed_live_bug(
            &cat,
            &root,
            "fenced",
            "open",
            "",
            &format!(
                "## Fix\n\nRecord it like this:\n\n```\n## Fix provenance\n\n\
                 - **SHA:** `655c0b6f`\n- **patch-id:** `{FIXTURE_PATCH_ID}`\n```\n"
            ),
        );
        // The pairing. Without it every assertion above is satisfied by a deleted check.
        seed_live_bug(
            &cat,
            &root,
            "anchored",
            "open",
            "",
            &declared_fix_provenance(),
        );
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_non_terminal_status_with_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert_eq!(
            v.len(),
            1,
            "a cited patch-id is a MENTION and declares nothing; only the bullet shape is a \
             claim: {v:#?}"
        );
        assert_eq!(
            v[0].artifact_id.as_deref(),
            Some("anchored"),
            "the one finding must be the record that declared its OWN anchor: {v:#?}"
        );
    }

    #[tokio::test]
    /// **The property the fix bought, asserted directly: the two checks are INVERSES over one
    /// grammar, not two parsers with private opinions about what a patch-id means.** Both read
    /// [`structured_fix_pointers`] over the whole file, so on any live bug record exactly one of
    /// them can have something to say, decided by `status` alone.
    ///
    /// Four seeds because the property is a 2x2 — {declares, does not} x {terminal,
    /// non-terminal} — and a test over one row of it would pass under a scan that ignored
    /// `status` or one that ignored the body. Asserting the SIBLING's verdict on the same
    /// fixtures is what makes this a partition claim rather than two independent checks tested
    /// in one function: the mutation it kills is either scan drifting onto its own parser, which
    /// no single-check test can see.
    ///
    /// It also pins that the grammar is whole-file. The prose-reading version needed a `## Fix`
    /// section narrowing to be wrong less often; re-introducing any such narrowing HERE and not
    /// in the sibling breaks the partition, and `provenance-under-its-own-heading` is the seed
    /// that reds on it.
    async fn non_terminal_status_with_fix_anchor_and_its_sibling_partition_one_grammar() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "provenance-under-its-own-heading",
            "open",
            "",
            &declared_fix_provenance(),
        );
        seed_live_bug(
            &cat,
            &root,
            "open-and-undeclared",
            "open",
            "",
            "## Fix\n\nNot designed.\n",
        );
        seed_live_bug(
            &cat,
            &root,
            "fixed-and-declared",
            "fixed",
            "",
            &declared_fix_provenance(),
        );
        seed_live_bug(
            &cat,
            &root,
            "fixed-and-undeclared",
            "fixed",
            "",
            "## Fix\n\nLanded, somewhere.\n",
        );
        let ctx = ctx_rooted_at(cat, &root);

        let (mine, sibling) = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            let mine = scan_non_terminal_status_with_fix_anchor(&mut scope, &cat.conn).unwrap();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            let sibling = scan_terminal_status_without_fix_anchor(&mut scope, &cat.conn).unwrap();
            (mine, sibling)
        };

        let mine_ids: Vec<&str> = mine
            .iter()
            .filter_map(|v| v.artifact_id.as_deref())
            .collect();
        assert_eq!(
            mine_ids,
            vec!["provenance-under-its-own-heading"],
            "non-terminal + declared is exactly this check's subject, and the declaration is \
             read wherever it sits: {mine:#?}"
        );
        let sibling_ids: Vec<&str> = sibling
            .iter()
            .filter_map(|v| v.artifact_id.as_deref())
            .collect();
        assert_eq!(
            sibling_ids,
            vec!["fixed-and-undeclared"],
            "terminal + undeclared is exactly the sibling's subject; the same parser must \
             discharge it on `fixed-and-declared`: {sibling:#?}"
        );
    }

    #[tokio::test]
    /// `zombie` means *no longer observed, root cause unconfirmed* — fixed once, recurred, now
    /// watched. Its anchor is genuine and its non-terminal status is correct, so firing would
    /// demand a status change that is wrong. Mirror of
    /// `terminal_status_without_fix_anchor_ignores_wontfix`, read from the other end.
    ///
    /// The `investigating` seed is the control: both records carry the SAME declaration, so the
    /// only thing separating them is the status filter this test is about.
    async fn non_terminal_status_with_fix_anchor_ignores_zombie() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        let body = declared_fix_provenance();
        seed_live_bug(&cat, &root, "watched", "zombie", "", &body);
        seed_live_bug(&cat, &root, "working", "investigating", "", &body);
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_non_terminal_status_with_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert_eq!(
            v.len(),
            1,
            "zombie owes no flip; investigating does: {v:#?}"
        );
        assert_eq!(v[0].artifact_id.as_deref(), Some("working"));
    }

    #[tokio::test]
    /// The IC-3 guard for this feature: a `taken` bug that declares a fix anchor owes a status
    /// flip exactly as `open` and `investigating` do. If the SQL in
    /// `scan_non_terminal_status_with_fix_anchor` is not widened, this is silent.
    async fn non_terminal_status_with_fix_anchor_covers_taken() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "claimed-but-fixed",
            "taken",
            "claimed_by: sid-x\n",
            &declared_fix_provenance(),
        );
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_non_terminal_status_with_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert_eq!(
            v.len(),
            1,
            "a `taken` record with a fix anchor must be reported: {v:#?}"
        );
        assert_eq!(v[0].artifact_id.as_deref(), Some("claimed-but-fixed"));
    }

    #[tokio::test]
    /// A partial fix whose landed half is declared is legitimately still open. `unverified:`
    /// is defined as *what the status does not establish*, so it is the right escape and the
    /// check reuses it rather than inventing a second field. An EMPTY value counts as absent,
    /// matching the sibling and the guide: presence is what a query reads.
    ///
    /// **Both seeds must carry a real DECLARATION for either assertion to mean anything.** The
    /// `unverified` branch is only reached once the anchor test has passed; seed prose here and
    /// `declared` is skipped one guard earlier, so the test would report coverage of the
    /// discharge while never executing it. `CLAUDE.md` § *Testing Discipline* — a case exercises
    /// the guard it names only if every OTHER guard admits its input.
    async fn non_terminal_status_with_fix_anchor_is_discharged_by_a_non_empty_unverified() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        let body = declared_fix_provenance();
        seed_live_bug(
            &cat,
            &root,
            "declared",
            "open",
            "unverified: 'phase 2 has not landed'\n",
            &body,
        );
        seed_live_bug(&cat, &root, "hollow", "open", "unverified:\n", &body);
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_non_terminal_status_with_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert_eq!(v.len(), 1, "only the empty declaration still owes: {v:#?}");
        assert_eq!(v[0].artifact_id.as_deref(), Some("hollow"));
    }

    #[tokio::test]
    /// Archived records are out of scope, same precedent as the sibling.
    ///
    /// **Seeded by hand rather than with [`seed_archived_bug`], and that is load-bearing.** That
    /// helper hardcodes `status: fixed`, which this check's SQL never selects — so using it here
    /// would make the test pass without ever reaching the path-component skip it exists to
    /// verify. An inert fixture that reads as coverage is worse than no test. The body must be a
    /// real declaration for the same reason: prose would be refused by the anchor test, one
    /// guard later than the skip under test.
    async fn non_terminal_status_with_fix_anchor_leaves_archived_records_alone() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        let dir = root.join("docs").join("issues").join("archive");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("stale.md");
        std::fs::write(
            &path,
            format!(
                "---\nkind: bug\nstatus: open\n---\n\n# BUG: stale\n\n{}",
                declared_fix_provenance()
            ),
        )
        .unwrap();
        let row = TestArtifactRowBuilder::new("stale")
            .with_abs_path(&path)
            .with_kind("bug")
            .with_status("open")
            .build();
        art_upsert(&cat, &row).unwrap();
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_non_terminal_status_with_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert!(v.is_empty(), "archived records are out of scope: {v:#?}");
    }

    #[tokio::test]
    /// **Every fixture here is a real shape from the live corpus, and this test exists because
    /// the check shipped without it and was wrong.** Its first run against the real
    /// `docs/issues/` tree returned 5 findings, 4 of them false — patch-ids in
    /// `## Symptom (Effect)`, `## Evidence`, and `## References` twice, each citing the commit
    /// the bug was OBSERVED at or a peer commit offered as evidence.
    ///
    /// The premise that failed: *a 40-hex following the literal `patch-id` is produced by one
    /// act only, closing a bug*. False, because `CLAUDE.md` instructs authors to cite ANY commit
    /// by SHA and patch-id, so the label is corpus-wide vocabulary. That is the sibling's
    /// observed-at-hash decoy arriving one level up, at the label assumed immune to it.
    ///
    /// **The unit suite could not have caught it**: the fixtures encoded the same premise as the
    /// implementation, so they agreed. Only the shipped check run over the corpus disagreed.
    ///
    /// The first repair scoped the scan to a `## Fix` section, which took 4-false-of-5 down to
    /// 1-false-of-2 and could not reach zero — a citation inside `## Fix` is the same bytes as a
    /// claim. Hence `in-the-fix-section-too`, the seed that reds on any return to a
    /// section-scoped prose read: under the bullet grammar the SECTION is not what decides, the
    /// SHAPE is, so all four of these are equally silent.
    async fn non_terminal_status_with_fix_anchor_ignores_a_prose_patch_id_in_every_section() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        for (name, section) in [
            ("observed", "## Symptom (Effect)"),
            ("evidenced", "## Evidence"),
            ("referenced", "## References"),
            ("in-the-fix-section-too", "## Fix"),
        ] {
            seed_live_bug(
                &cat,
                &root,
                name,
                "open",
                "",
                &format!("{section}\n\nMeasured at `83125c1f` (patch-id `{FIXTURE_PATCH_ID}`).\n"),
            );
        }
        // The control: the declaration shape, in a record that is otherwise identical. Without
        // it a scan that had been deleted outright would pass this test.
        seed_live_bug(
            &cat,
            &root,
            "anchored",
            "open",
            "",
            &format!(
                "## Evidence\n\nSeen at `dead1234`.\n\n{}",
                declared_fix_provenance()
            ),
        );
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_non_terminal_status_with_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert_eq!(v.len(), 1, "only the declared anchor counts: {v:#?}");
        assert_eq!(v[0].artifact_id.as_deref(), Some("anchored"));
    }
    #[tokio::test]
    async fn non_terminal_status_with_fix_anchor_does_not_report_a_row_under_a_sibling_root() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling_root).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        // A real declaration: the scope filter runs LAST, so a prose body would be dropped by
        // the anchor test and the row would never reach the code this test is about.
        seed_live_bug(
            &cat,
            &sibling_root,
            "anchored",
            "open",
            "",
            &declared_fix_provenance(),
        );
        let ctx = ctx_rooted_at(cat, &active_root);

        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let v = {
            let cat = ctx.catalog.lock();
            scan_non_terminal_status_with_fix_anchor(&mut ds, &cat.conn).unwrap()
        };
        assert!(
            v.is_empty(),
            "the sibling-root row must not be reported: {v:#?}"
        );
        let scoped_out = ds
            .scoped_out()
            .get("non_terminal_status_with_fix_anchor")
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            scoped_out.values().sum::<usize>(),
            1,
            "the sibling-root row must be COUNTED as scoped out, not silently dropped: \
             {scoped_out:?}"
        );
    }

    // ---- open_bug_cited_from_source ---------------------------------------------------

    /// A repo whose single commit is backdated by `days_ago`, carrying one source file.
    ///
    /// Backdating is the whole fixture. The check's discriminator is *citation age*, and a
    /// repo committed `now` puts every path inside the settling window — so a fixture built
    /// the ordinary way exercises only the suppression branch and would let a check that
    /// never fires pass every test.
    fn git_fixture_with_backdated_source(
        citing_rel: &str,
        content: &str,
        days_ago: i64,
    ) -> (tempfile::TempDir, std::path::PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let repo = git2::Repository::init(&root).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Test").unwrap();
        config.set_str("user.email", "test@test.com").unwrap();

        let full = root.join(citing_rel);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(&full, content).unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(std::path::Path::new(citing_rel)).unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let when = git2::Time::new(chrono::Utc::now().timestamp() - days_ago * 86_400, 0);
        let sig = git2::Signature::new("Test", "test@test.com", &when).unwrap();
        repo.commit(Some("HEAD"), &sig, &sig, "seed", &tree, &[])
            .unwrap();
        (tmp, root)
    }

    /// The load-bearing test, and the second assertion is why.
    ///
    /// The seeded bug declares **no fix anchor at all** — that is deliberately the shape
    /// [`scan_non_terminal_status_with_fix_anchor`] is blind to, and it is the shape all four
    /// of the 2026-09-06 stale records were in. Asserting only that the new check fires would
    /// certify a branch that was never in doubt; asserting that the SIBLING stays silent on
    /// the same fixture is what shows the new check reaches a case the existing one cannot.
    ///
    /// The uncited bug is the population control: a check that fired on every open record
    /// would pass without it.
    #[tokio::test]
    async fn open_bug_cited_from_settled_source_fires_where_no_fix_anchor_exists() {
        let (_tmp, root) = git_fixture_with_backdated_source(
            "src/thing.rs",
            "//! Shaped this way because of docs/issues/stale.md\npub fn f() {}\n",
            30,
        );
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "stale",
            "open",
            "",
            "## Fix\n\nNot implemented.",
        );
        seed_live_bug(
            &cat,
            &root,
            "uncited",
            "open",
            "",
            "## Fix\n\nNot implemented.",
        );
        let ctx = ctx_rooted_at(cat, &root);

        let (v, health) = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_open_bug_cited_from_source(&ctx, &mut scope, &cat.conn).unwrap()
        };
        assert_eq!(v.len(), 1, "only the cited bug fires: {v:#?}");
        assert_eq!(v[0].artifact_id.as_deref(), Some("stale"));
        assert!(
            v[0].detail.contains("src/thing.rs"),
            "the finding must name the citing file, or the reader cannot check it: {}",
            v[0].detail
        );
        assert_eq!(
            health["live_bugs_in_scope"], 2,
            "a zero must be able to name its denominator: {health}"
        );

        // The whole justification for this check existing.
        let sibling = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_non_terminal_status_with_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert!(
            sibling.is_empty(),
            "the existing anchor check must be BLIND to this fixture — if it fires, this new \
             check is redundant and its RED proves nothing: {sibling:#?}"
        );
    }

    /// False-positive class 1, committed half: a fix in flight cites its own still-open bug,
    /// and the citing commit landed inside the settling window. Firing here would mean
    /// reporting the working state of whoever is doing the thing the check exists to reward.
    #[tokio::test]
    async fn a_citation_committed_inside_the_settling_window_is_silent() {
        let (_tmp, root) = git_fixture_with_backdated_source(
            "src/thing.rs",
            "//! In progress, see docs/issues/stale.md\npub fn f() {}\n",
            1,
        );
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(&cat, &root, "stale", "open", "", "## Fix\n\nIn progress.");
        let ctx = ctx_rooted_at(cat, &root);

        let (v, health) = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_open_bug_cited_from_source(&ctx, &mut scope, &cat.conn).unwrap()
        };
        assert!(v.is_empty(), "a day-old citation has not settled: {v:#?}");
        // Counted, not merely dropped: an uncounted suppression makes a suppressed corpus
        // indistinguishable from an empty one, which is the failure this whole check exists
        // to answer one layer up.
        assert_eq!(
            health["suppressed_as_unsettled"], 1,
            "the suppression must be visible in the health block: {health}"
        );
    }

    /// False-positive class 1, uncommitted half. The commit-age test alone cannot see this:
    /// the citing file's last commit is old, but the citation was added minutes ago and is
    /// still in the working tree. Without the `status_file` half, the check fires on every
    /// in-flight fix whose module happens to be otherwise stable.
    #[tokio::test]
    async fn a_citation_still_dirty_in_the_working_tree_is_silent() {
        let (_tmp, root) = git_fixture_with_backdated_source("src/thing.rs", "pub fn f() {}\n", 30);
        // The citation is added AFTER the backdated commit, so the path is absent from
        // `recently_touched` and only the working-tree test can catch it.
        std::fs::write(
            root.join("src/thing.rs"),
            "//! Just wrote this, see docs/issues/stale.md\npub fn f() {}\n",
        )
        .unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(&cat, &root, "stale", "open", "", "## Fix\n\nIn progress.");
        let ctx = ctx_rooted_at(cat, &root);

        let (v, _health) = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_open_bug_cited_from_source(&ctx, &mut scope, &cat.conn).unwrap()
        };
        assert!(
            v.iter().all(|x| x.check != "open_bug_cited_from_source"),
            "an uncommitted citation is a fix in flight, not a stale record: {v:#?}"
        );
        // 2026-09-16: this fixture IS the in-flight case, so it is also the positive fixture
        // for `open_bug_under_live_edit`, which exists to surface exactly what the assertion
        // above suppresses. Pinned here, not only in that check's own tests, because the bare
        // `v.is_empty()` this replaced would go green again the moment the complement stopped
        // firing — suppression and surfacing are one decision, and a test that pins only the
        // suppressing half cannot tell a working complement from a deleted one.
        assert_eq!(
            v.iter()
                .filter(|x| x.check == "open_bug_under_live_edit")
                .count(),
            1,
            "and the complement must SURFACE what this one suppresses: {v:#?}"
        );
    }

    /// Markdown is excluded from the scanned population by design — one document citing
    /// another is ordinary cross-referencing and carries no claim about code. Without this
    /// test the exclusion is a line in a `const` that any tidy-up could widen, and widening
    /// it is monotone: the check would only ever report MORE, so nothing else would red.
    #[tokio::test]
    async fn a_markdown_citation_is_not_a_source_citation() {
        let (_tmp, root) = git_fixture_with_backdated_source(
            "docs/notes.md",
            "See docs/issues/stale.md for background.\n",
            30,
        );
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "stale",
            "open",
            "",
            "## Fix\n\nNot implemented.",
        );
        let ctx = ctx_rooted_at(cat, &root);

        let (v, health) = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_open_bug_cited_from_source(&ctx, &mut scope, &cat.conn).unwrap()
        };
        assert!(v.is_empty(), "markdown is not source: {v:#?}");
        assert_eq!(
            health["source_files_scanned"], 0,
            "and it must not even be scanned, or the exclusion is happening by accident \
             somewhere downstream: {health}"
        );
    }

    /// An ARCHIVED, terminal bug cited from source is the normal healthy end state — the fix
    /// shipped, the record was filed, and the comment still points at it.
    ///
    /// **This test does NOT cover the archive-path filter, and says so because it looks like
    /// it does.** `seed_archived_bug` writes `status: fixed`, so the SQL `status IN (…)`
    /// predicate excludes this row before the path filter is ever consulted. Measured by
    /// mutation 2026-09-06: replacing the `"archive"` component test with a string that
    /// matches nothing left this test GREEN. What it actually pins is the status filter.
    /// The path filter is isolated by
    /// [`an_open_status_bug_under_archive_is_silent`] — keep both.
    #[tokio::test]
    async fn an_archived_bug_cited_from_source_is_silent() {
        let (_tmp, root) = git_fixture_with_backdated_source(
            "src/thing.rs",
            "//! See docs/issues/archive/done.md\npub fn f() {}\n",
            30,
        );
        let cat = Catalog::open_in_memory().unwrap();
        seed_archived_bug(&cat, &root, "done", "## Fix\n\nShipped.");
        let ctx = ctx_rooted_at(cat, &root);

        let (v, _health) = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_open_bug_cited_from_source(&ctx, &mut scope, &cat.conn).unwrap()
        };
        assert!(
            v.is_empty(),
            "an archived bug cited from source is the success state: {v:#?}"
        );
    }
    #[tokio::test]
    async fn open_bug_cited_from_source_does_not_report_a_row_under_a_sibling_root() {
        // Same shape as `conditional_past_due_does_not_report_a_row_under_a_sibling_root`:
        // the bug row lives OUTSIDE the active project's root, so a real `Scope::Project`
        // must refuse it before it is even resolved against `cp.git_root`, and the refusal
        // must be COUNTED under this check's own name.
        let (_tmp, root) = git_fixture_with_backdated_source(
            "src/thing.rs",
            "//! Shaped this way because of docs/issues/stale.md\npub fn f() {}\n",
            30,
        );
        let sibling_tmp = tempfile::tempdir().unwrap();
        let sibling_root = sibling_tmp.path().join("sibling-project");
        std::fs::create_dir_all(&sibling_root).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &sibling_root,
            "stale",
            "open",
            "",
            "## Fix\n\nNot implemented.",
        );
        let ctx = ctx_rooted_at(cat, &root);

        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let (v, health) = {
            let cat = ctx.catalog.lock();
            scan_open_bug_cited_from_source(&ctx, &mut ds, &cat.conn).unwrap()
        };
        assert!(
            v.is_empty(),
            "the sibling-root row must not be reported: {v:#?}"
        );
        assert_eq!(
            health["live_bugs_in_scope"], 0,
            "the sibling-root row must not count toward the in-scope denominator: {health}"
        );
        let scoped_out = ds
            .scoped_out()
            .get("open_bug_cited_from_source")
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            scoped_out.values().sum::<usize>(),
            1,
            "the sibling-root row must be COUNTED as scoped out, not silently dropped: \
             {scoped_out:?}"
        );
    }
    /// A repo whose history is `1 + fillers` commits, OLDEST FIRST: the first adds `first_rel`,
    /// each later one adds one `filler-{i}.txt`. Committer times rise one minute per commit and
    /// all sit inside any realistic cutoff, so `Sort::TIME` order is the commit order and the
    /// commit CEILING is the only bound that can cut the walk short — which is the property
    /// the walk-ceiling tests need and the one `git_fixture_with_backdated_source` cannot give.
    fn git_fixture_with_history(
        first_rel: &str,
        first_content: &str,
        fillers: usize,
    ) -> (tempfile::TempDir, std::path::PathBuf) {
        git_fixture_with_history_aged(first_rel, first_content, fillers, 120, 60)
    }

    /// [`git_fixture_with_history`] with the clock chosen: the NEWEST commit is `newest_age_secs`
    /// old and each earlier commit is `step_secs` older than the one after it, so a test can put
    /// the settle-window cutoff between two chosen commits and ask whether the ceiling bit
    /// before or after it.
    fn git_fixture_with_history_aged(
        first_rel: &str,
        first_content: &str,
        fillers: usize,
        newest_age_secs: i64,
        step_secs: i64,
    ) -> (tempfile::TempDir, std::path::PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let repo = git2::Repository::init(&root).unwrap();
        let now = chrono::Utc::now().timestamp();
        let mut parent: Option<git2::Oid> = None;
        for i in 0..=fillers {
            let rel = if i == 0 {
                first_rel.to_string()
            } else {
                format!("filler-{i}.txt")
            };
            let full = root.join(&rel);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(&full, if i == 0 { first_content } else { "x" }).unwrap();
            let mut index = repo.index().unwrap();
            index.add_path(std::path::Path::new(&rel)).unwrap();
            index.write().unwrap();
            let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
            let age = newest_age_secs + step_secs * (fillers - i) as i64;
            let when = git2::Time::new(now - age, 0);
            let sig = git2::Signature::new("Test", "test@test.com", &when).unwrap();
            let parents: Vec<git2::Commit> = parent
                .map(|p| repo.find_commit(p).unwrap())
                .into_iter()
                .collect();
            let refs: Vec<&git2::Commit> = parents.iter().collect();
            parent = Some(
                repo.commit(Some("HEAD"), &sig, &sig, "step", &tree, &refs)
                    .unwrap(),
            );
        }
        (tmp, root)
    }

    /// A repo of `total` commits that all sit inside the settle window and all share ONE tree
    /// (the first commit adds `first_rel`; the rest change nothing), so building past the
    /// production ceiling of 4,000 is cheap enough to drive `call()` with the real bound.
    fn git_fixture_with_many_commits(
        first_rel: &str,
        first_content: &str,
        total: usize,
    ) -> (tempfile::TempDir, std::path::PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let repo = git2::Repository::init(&root).unwrap();
        let full = root.join(first_rel);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(&full, first_content).unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(std::path::Path::new(first_rel)).unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let now = chrono::Utc::now().timestamp();
        let mut parent: Option<git2::Oid> = None;
        for i in 0..total {
            let when = git2::Time::new(now - 3600 + i as i64, 0);
            let sig = git2::Signature::new("Test", "test@test.com", &when).unwrap();
            let parents: Vec<git2::Commit> = parent
                .map(|p| repo.find_commit(p).unwrap())
                .into_iter()
                .collect();
            let refs: Vec<&git2::Commit> = parents.iter().collect();
            parent = Some(
                repo.commit(Some("HEAD"), &sig, &sig, "step", &tree, &refs)
                    .unwrap(),
            );
        }
        (tmp, root)
    }

    /// The walk's commit ceiling is a bound; a result returned at it must say so.
    ///
    /// Drives `paths_touched_since` with a ceiling small enough that a 5-commit fixture
    /// reaches it (the `max_commits` parameter exists for this — no 4,000-commit repo
    /// needed). The three ceilings bracket the boundary on purpose: one BELOW the history
    /// (reached), one EXACTLY at it (the walk saw every commit, so the ceiling is NOT
    /// reached — a flag raised on `seen >= max` instead of on an actual unread commit would
    /// read `true` here), and one above it. The SET is pinned exactly at the first ceiling
    /// (`len == 3`, the oldest file absent), so a ceiling moved by one commit
    /// (`seen > max_commits`) cannot pass on its flags alone.
    #[test]
    fn paths_touched_since_reports_whether_its_commit_ceiling_cut_the_walk_short() {
        let (_tmp, root) = git_fixture_with_history("src/first.rs", "//! first\n", 4);
        let repo = git2::Repository::open(&root).unwrap();

        let walk = paths_touched_since(&repo, 0, 3, None);
        assert!(
            walk.ceiling_reached,
            "5 commits against a ceiling of 3: the walk stopped with commits unread and must \
             say so"
        );
        assert_eq!(
            walk.paths.len(),
            3,
            "exactly the newest 3 commits are walked — one more means the ceiling moved: {:?}",
            walk.paths
        );
        assert!(
            walk.paths.contains("filler-4.txt")
                && walk.paths.contains("filler-3.txt")
                && walk.paths.contains("filler-2.txt")
                && !walk.paths.contains("filler-1.txt")
                && !walk.paths.contains("src/first.rs"),
            "the newest 3 commits are walked and no older one is: {:?}",
            walk.paths
        );

        let walk = paths_touched_since(&repo, 0, 5, None);
        assert!(
            !walk.ceiling_reached && !walk.ceiling_reached_in_window,
            "a ceiling EQUAL to the history length reaches no unread commit, so the set is \
             complete and must not be flagged"
        );
        assert_eq!(
            walk.paths.len(),
            5,
            "every commit's file is present: {:?}",
            walk.paths
        );

        let walk = paths_touched_since(&repo, 0, 4000, None);
        assert!(
            !walk.ceiling_reached,
            "a ceiling above the history never bites"
        );
        assert!(!walk.unavailable, "a readable history is not unavailable");
    }
    /// Asked about a few paths, the walk answers for exactly those. A candidate that a walked
    /// commit touched is present; one that only an UNWALKED (older) commit touched is not; and a
    /// path nobody asked about is never returned, however recently it changed. The caller reads
    /// absence as "not recently touched", so the walk's bounds are unchanged by the question.
    #[test]
    fn paths_touched_since_answers_only_for_the_candidates_it_was_given() {
        let (_tmp, root) = git_fixture_with_history("src/first.rs", "//! first\n", 4);
        let repo = git2::Repository::open(&root).unwrap();
        let asked = vec![
            "filler-4.txt".to_string(),
            "filler-1.txt".to_string(),
            "src/first.rs".to_string(),
        ];

        // Ceiling 3 walks the newest three commits: filler-4, filler-3, filler-2.
        let walk = paths_touched_since(&repo, 0, 3, Some(&asked));

        let expected: std::collections::HashSet<String> =
            std::collections::HashSet::from(["filler-4.txt".to_string()]);
        assert_eq!(
            walk.paths, expected,
            "filler-4 is walked and asked about; filler-1 and first.rs are asked about but only \
         unwalked commits touched them; filler-3 and filler-2 were walked but not asked about"
        );
        assert!(
            walk.ceiling_reached,
            "the candidate list must not change the walk's own bound"
        );
    }

    /// A candidate is a literal path, not a pattern: a name with glob characters is found as
    /// written, and a pattern is not expanded into the files it would match.
    #[test]
    fn paths_touched_since_matches_a_candidate_literally_not_as_a_glob() {
        let (_tmp, root) = git_fixture_with_history("src/a[1].rs", "x", 1);
        let repo = git2::Repository::open(&root).unwrap();

        let named = vec!["src/a[1].rs".to_string()];
        let walk = paths_touched_since(&repo, 0, 4000, Some(&named));
        assert!(
            walk.paths.contains("src/a[1].rs"),
            "a bracketed file name is found as written: {:?}",
            walk.paths
        );

        let pattern = vec!["filler-*.txt".to_string()];
        let walk = paths_touched_since(&repo, 0, 4000, Some(&pattern));
        assert!(
            walk.paths.is_empty(),
            "a candidate is not a pattern, so `filler-*.txt` names no file: {:?}",
            walk.paths
        );
    }

    /// An empty candidate list is a question about no path: nothing is returned, and the walk
    /// still reports its own bound (an empty list must not mean "every path").
    #[test]
    fn paths_touched_since_with_no_candidates_returns_nothing_and_still_reports_its_bound() {
        let (_tmp, root) = git_fixture_with_history("src/first.rs", "//! first\n", 4);
        let repo = git2::Repository::open(&root).unwrap();

        let walk = paths_touched_since(&repo, 0, 3, Some(&[]));

        assert!(
            walk.paths.is_empty(),
            "no candidate was asked about, so none is touched: {:?}",
            walk.paths
        );
        assert!(walk.ceiling_reached, "5 commits against a ceiling of 3");
    }

    /// Reaching the ceiling is harmful only when it happens INSIDE the settle window; reached
    /// after the walk has passed the cutoff it is the ordinary state of any long history, and
    /// a flag that is `true` on both sides tells a reader nothing (it was `true` on every call
    /// on this repo). Six commits aged 0.5, 2.5, 4.5, 6.5, 8.5, 10.5 days against a 7-day
    /// cutoff — no commit sits on the cutoff, so the verdict cannot flap on a test's clock.
    #[test]
    fn the_ceiling_is_only_harmful_when_it_bites_inside_the_settle_window() {
        const DAY: i64 = 86_400;
        let (_tmp, root) =
            git_fixture_with_history_aged("src/first.rs", "//! first\n", 5, DAY / 2, 2 * DAY);
        let repo = git2::Repository::open(&root).unwrap();
        let cutoff = chrono::Utc::now().timestamp() - 7 * DAY;

        // Ceiling 3 stops after the 4.5-day commit; the 6.5-day commit is unread and inside
        // the window. The harmful case.
        let walk = paths_touched_since(&repo, cutoff, 3, None);
        assert!(walk.ceiling_reached, "6 commits against a ceiling of 3");
        assert!(
            walk.ceiling_reached_in_window,
            "the last commit read is 4.5 days old, inside the 7-day window, with the \
             6.5-day commit unread: the set is a lower bound and must say so"
        );

        // Ceiling 5 stops after the 8.5-day commit — already past the cutoff. The ceiling
        // bit, and the unread tail is only older history: harmless, and must read so.
        let walk = paths_touched_since(&repo, cutoff, 5, None);
        assert!(
            walk.ceiling_reached,
            "the ceiling still bit: the 10.5-day commit is unread"
        );
        assert!(
            !walk.ceiling_reached_in_window,
            "the last commit read is 8.5 days old, past the cutoff: nothing in the window is \
             unread, so this must NOT read as truncation"
        );

        // Ceiling 6 reads all six commits: complete.
        let walk = paths_touched_since(&repo, cutoff, 6, None);
        assert!(
            !walk.ceiling_reached && !walk.ceiling_reached_in_window,
            "the whole history was read"
        );
    }

    /// `(empty, false)` used to be returned when the history could not be opened, which the
    /// health block's own comment defined as "walked to the end". An unborn HEAD fails
    /// `push_head`; the result must say the history was unavailable instead.
    #[test]
    fn an_unreadable_history_is_reported_unavailable_not_complete() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(tmp.path()).unwrap();

        let walk = paths_touched_since(&repo, 0, 4000, None);
        assert!(
            walk.unavailable,
            "a repository with no HEAD commit was not read at all"
        );
        assert!(walk.paths.is_empty());
        assert!(
            !walk.ceiling_reached && !walk.ceiling_reached_in_window,
            "no ceiling was reached: nothing was read"
        );
    }

    /// The same disclosure as it reaches the caller: the health block `doctor` publishes at
    /// `catalog_health.open_bug_source_citations`. The ceiling is injected through the
    /// `_walking` seam (the production wrapper pins it at `MAX_WALK_COMMITS`), because the
    /// real bound is 4,000 commits. Both sides of the harm distinction are asserted:
    /// `walk_truncated` is `true` only when the ceiling bit inside the window, while
    /// `walk_ceiling_reached` is `true` on both — so `walk_truncated` has a reading that
    /// `walk_ceiling_reached` lacks.
    #[tokio::test]
    async fn open_bug_cited_from_source_health_says_when_the_walk_was_truncated() {
        const DAY: i64 = 86_400;
        // Ages 0.5, 2.5, 4.5, 6.5, 8.5, 10.5 days against the check's 7-day settle window.
        let (_tmp, root) = git_fixture_with_history_aged(
            "src/thing.rs",
            "//! Shaped this way because of docs/issues/stale.md\npub fn f() {}\n",
            5,
            DAY / 2,
            2 * DAY,
        );
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "stale",
            "open",
            "",
            "## Fix\n\nNot implemented.",
        );
        let ctx = ctx_rooted_at(cat, &root);
        let scan = |max_walk: usize| {
            let cat = ctx.catalog.lock();
            let mut ds =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_open_bug_cited_from_source_walking(&ctx, &mut ds, &cat.conn, max_walk)
                .unwrap()
                .1
        };

        let health = scan(3);
        assert_eq!(
            health["walk_truncated"],
            json!(true),
            "the ceiling bit with the 4.5-day commit last read and the 6.5-day one unread: \
             `recently_touched` is a lower bound, and a reader of this block must be told: \
             {health}"
        );
        assert_eq!(health["walk_ceiling_reached"], json!(true), "{health}");
        assert_eq!(
            health["walk_max_commits"],
            json!(3),
            "the ceiling is part of the disclosure: {health}"
        );

        let health = scan(5);
        assert_eq!(
            health["walk_ceiling_reached"],
            json!(true),
            "the ceiling still bit: {health}"
        );
        assert_eq!(
            health["walk_truncated"],
            json!(false),
            "the walk had passed the 7-day cutoff (8.5-day commit last read), so the unread \
             tail is only older history and this must not read as truncation: {health}"
        );

        let health = scan(4000);
        assert_eq!(
            health["walk_truncated"],
            json!(false),
            "a walk that reached the end of history says so, rather than omitting the field: \
             {health}"
        );
        assert_eq!(health["walk_ceiling_reached"], json!(false), "{health}");
        assert_eq!(health["walk_unavailable"], json!(false), "{health}");
    }

    /// The disclosure as the CALLER reads it, through `call()` with the production ceiling:
    /// `catalog_health.open_bug_source_citations.walk_truncated`. The scan-level test above
    /// proves the field with an injected ceiling; this one proves it survives to the response
    /// shape the `Marker` of the `doctor.recently_touched_walk` probe row names. 4,002 commits
    /// inside the settle window against the real 4,000 bound is the harmful case.
    #[tokio::test]
    async fn call_publishes_walk_truncated_when_the_production_ceiling_bites_in_the_window() {
        let (_tmp, root) = git_fixture_with_many_commits(
            "src/thing.rs",
            "//! Shaped this way because of docs/issues/stale.md\npub fn f() {}\n",
            4002,
        );
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "stale",
            "open",
            "",
            "## Fix\n\nNot implemented.",
        );
        let ctx = checkout_ctx(cat, &root);
        let out = call(&ctx, json!({})).await.unwrap();

        assert_eq!(
            out.pointer("/catalog_health/open_bug_source_citations/walk_truncated"),
            Some(&json!(true)),
            "4,002 in-window commits against the 4,000 ceiling: {out:#?}"
        );
        assert_eq!(
            out.pointer("/catalog_health/open_bug_source_citations/walk_max_commits"),
            Some(&json!(4000)),
            "the production ceiling is published beside the flag: {out:#?}"
        );
    }

    /// THE CASE THIS CHECK EXISTS FOR, measured 2026-09-16.
    ///
    /// A session writes the regression test for a bug *before* fixing it, and cites the path
    /// the record is ABOUT to have — the archive one — while the record still sits in
    /// `docs/issues/`. `cited_issue_paths` extracts that token fine; the exact-path lookup
    /// `open_bug_cited_from_source` uses then resolves nothing, so the only signal that the
    /// bug is being worked is dropped by the LOOKUP, not by the extractor. The slug index is
    /// the whole reason this passes.
    ///
    /// LOAD-BEARING FIXTURE DETAIL: `guard.sh` is written *after* the fixture commits, so it
    /// is untracked and `status_file` reports it dirty. Commit it and this test still passes
    /// its citation assertion while measuring nothing — the check would be reading a settled
    /// file. The `..._is_silent_when_the_citer_is_clean` sibling is what pins that direction.
    #[tokio::test]
    async fn open_bug_under_live_edit_fires_on_a_dirty_citer_that_names_the_archive_path() {
        let (_tmp, root) =
            git_fixture_with_backdated_source("src/thing.rs", "//! unrelated\npub fn f() {}\n", 30);
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "silent-push",
            "open",
            "",
            "## Fix\n\nNot applied.",
        );
        std::fs::write(
            root.join("guard.sh"),
            "# docs/issues/archive/silent-push.md\nrun_case\n",
        )
        .unwrap();
        let ctx = ctx_rooted_at(cat, &root);

        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let (v, health) = {
            let cat = ctx.catalog.lock();
            scan_open_bug_cited_from_source(&ctx, &mut ds, &cat.conn).unwrap()
        };

        let rows: Vec<_> = v
            .iter()
            .filter(|x| x.check == "open_bug_under_live_edit")
            .collect();
        assert_eq!(
            rows.len(),
            1,
            "an archive-path citation from a DIRTY file must reach the live record: {v:#?}"
        );
        assert!(
            rows[0].detail.contains("guard.sh"),
            "the row must name the file holding the edit, not merely that one exists: {}",
            rows[0].detail
        );
        assert_eq!(
            health["bugs_under_live_edit"], 1,
            "the health block must count it: {health}"
        );
        assert!(
            v.iter().all(|x| x.check != "open_bug_cited_from_source"),
            "the settled check must stay silent on an in-flight citation — that suppression \
             is its false-positive class 1, and this check is its complement, not its \
             replacement: {v:#?}"
        );
    }

    /// The direction the test above is monotone under, pinned separately.
    ///
    /// A citation alone must not fire this: the claim is about UNCOMMITTED work. Without this,
    /// a check that reported every citing file would satisfy the sibling assertion above and
    /// measure nothing.
    #[tokio::test]
    async fn open_bug_under_live_edit_is_silent_when_the_citer_is_clean() {
        let (_tmp, root) = git_fixture_with_backdated_source(
            "guard.sh",
            "# docs/issues/archive/silent-push.md\nrun_case\n",
            30,
        );
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "silent-push",
            "open",
            "",
            "## Fix\n\nNot applied.",
        );
        let ctx = ctx_rooted_at(cat, &root);

        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let (v, health) = {
            let cat = ctx.catalog.lock();
            scan_open_bug_cited_from_source(&ctx, &mut ds, &cat.conn).unwrap()
        };

        assert!(
            v.iter().all(|x| x.check != "open_bug_under_live_edit"),
            "a committed, clean citer is not in-flight work: {v:#?}"
        );
        assert_eq!(
            health["bugs_under_live_edit"], 0,
            "and the counter must agree with the rows: {health}"
        );
    }

    /// `taken` records already name a claimant, and the four `claim_*` checks own them.
    ///
    /// Reporting one here would tell a reader to go ask about a claim that is already
    /// declared — the exact noise this check was scoped to avoid.
    #[tokio::test]
    async fn open_bug_under_live_edit_skips_a_record_that_already_declares_a_claimant() {
        let (_tmp, root) =
            git_fixture_with_backdated_source("src/thing.rs", "//! unrelated\npub fn f() {}\n", 30);
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "silent-push",
            "taken",
            "",
            "## Fix\n\nNot applied.",
        );
        std::fs::write(
            root.join("guard.sh"),
            "# docs/issues/archive/silent-push.md\nrun_case\n",
        )
        .unwrap();
        let ctx = ctx_rooted_at(cat, &root);

        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let (v, _health) = {
            let cat = ctx.catalog.lock();
            scan_open_bug_cited_from_source(&ctx, &mut ds, &cat.conn).unwrap()
        };

        assert!(
            v.iter().all(|x| x.check != "open_bug_under_live_edit"),
            "a `taken` record is the claim feature working; the claim_* checks own it: {v:#?}"
        );
    }

    /// The archive-path filter, isolated — a bug whose STATUS is live while its FILE already
    /// sits under `archive/`.
    ///
    /// That combination is not hypothetical: measured on this repo 2026-09-06, the catalog
    /// reported `docs/issues/archive/2026-09-03-il4-deny-hook-will-deadlock-markdown-reads-\
    /// after-the-fold.md` with a live status while the file was already archived on disk —
    /// ordinary catalog/disk drift after a move. Without the path filter the check fires on
    /// every such row, and since a source comment citing an archived bug is the *correct* end
    /// state, it would fire on the repo's healthiest records.
    ///
    /// This is the test the mutation run demanded. Its sibling above passes with the filter
    /// disabled; this one does not.
    #[tokio::test]
    async fn an_open_status_bug_under_archive_is_silent() {
        let (_tmp, root) = git_fixture_with_backdated_source(
            "src/thing.rs",
            "//! See docs/issues/archive/drifted.md\npub fn f() {}\n",
            30,
        );
        let cat = Catalog::open_in_memory().unwrap();
        let dir = root.join("docs").join("issues").join("archive");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("drifted.md");
        std::fs::write(
            &path,
            "---\nkind: bug\nstatus: open\n---\n\n# BUG: drifted\n\n## Fix\n\nShipped.\n",
        )
        .unwrap();
        let row = TestArtifactRowBuilder::new("drifted")
            .with_abs_path(&path)
            .with_kind("bug")
            .with_status("open")
            .build();
        art_upsert(&cat, &row).unwrap();
        let ctx = ctx_rooted_at(cat, &root);

        let (v, health) = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_open_bug_cited_from_source(&ctx, &mut scope, &cat.conn).unwrap()
        };
        assert!(
            v.is_empty(),
            "a live-status row whose file is already archived must not fire — the path is \
             what settles it, not the status: {v:#?}"
        );
        assert_eq!(
            health["live_bugs_in_scope"], 0,
            "and it must be excluded from the DENOMINATOR too, or the health block reports a \
             population the check never considered: {health}"
        );
    }

    /// Pins the extractor's boundaries, INCLUDING the one it gets wrong.
    ///
    /// The wrapped case is asserted as **not found** on purpose. It is a real blind spot with
    /// a real instance in this repo (`src/librarian/tools/find.rs` carried a citation split
    /// across two comment lines), and writing it down as an expectation is what stops the next
    /// reader crediting the extractor with coverage it does not have. If someone teaches the
    /// extractor to rejoin continuation lines, this assertion reds and should be inverted —
    /// that is the intended signal, not a regression.
    #[test]
    fn cited_issue_paths_finds_inline_tokens_and_misses_wrapped_ones() {
        let found = cited_issue_paths(
            "/// see docs/issues/a.md and `docs/issues/b.md`.\n// docs/issues/c.md\n",
        );
        assert!(found.contains("docs/issues/a.md"), "bare: {found:?}");
        assert!(found.contains("docs/issues/b.md"), "backticked: {found:?}");
        assert!(
            found.contains("docs/issues/c.md"),
            "line comment: {found:?}"
        );

        let wrapped = cited_issue_paths("// docs/issues/2026-09-02-chunk-line-\n// ranges.md\n");
        assert!(
            wrapped.is_empty(),
            "KNOWN BLIND SPOT, asserted so it is not mistaken for coverage — whitespace \
             terminates the token, so a wrapped citation is invisible: {wrapped:?}"
        );
    }

    /// The discrimination that keeps the decoy heuristic honest. A 16-hex catalog id and a
    /// 40-hex patch-id are both all-hex, and both appear routinely in bug files — reporting
    /// either as a stray commit reference would make the finding untrustworthy.
    #[test]
    fn commit_like_hashes_excludes_catalog_ids_patch_ids_and_bare_numbers() {
        let text = "id `10d7e46375cc3053`, patch-id `e9f8df63b9113a5b4073deebc5501a2cb623287a`, \
                    line `1234567`, commit `6ce49487`, short `abc12`";
        assert_eq!(
            commit_like_hashes(text),
            vec!["6ce49487".to_string()],
            "only the 7-12 hex token containing a letter counts"
        );
    }
    /// The parity bug, pinned with the real shape that produced it.
    ///
    /// Found 2026-08-19 while checking why the shipped check reported zero hashes for
    /// `2026-08-18-three-ledgers-own-prefix-t-…`, which cites `c7bdfd22` three times. A lone
    /// backtick inside a fenced `grep` pattern left the file with an odd backtick count, and
    /// the first implementation split the WHOLE file on backticks and took alternate spans —
    /// so every inline span after that character was inverted and the hash read as prose.
    ///
    /// Two behaviours in one fixture, because they are one decision: fenced content is
    /// quoted material rather than this document's own references, and pairing per line stops
    /// a stray character corrupting anything past its own line.
    #[test]
    fn commit_like_hashes_survives_a_lone_backtick_inside_a_fence() {
        let text = "Intro `T-1` inline.\n\
                    ```\n\
                    git show `abc1234f` | git patch-id --stable\n\
                    grep -n '^#\\{1,6\\}[[:space:]]\\+`\\?T-[0-9]\\+' docs/x.md\n\
                    ```\n\
                    codescout `experiments` @ `c7bdfd22`. Measured against the catalog.\n";
        assert_eq!(
            commit_like_hashes(text),
            vec!["c7bdfd22".to_string()],
            "the fenced hash is quoted material and must not count, and the stray backtick \
             inside that fence must not invert the spans after it"
        );
    }
    /// The other half of the same decision, and the half the fence fixture does NOT cover.
    ///
    /// Written because a mutation exposed the gap: with fenced content skipped, the fence
    /// fixture's remaining backticks are even, so global pairing still passes it. Only a
    /// stray backtick in PROSE separates the two designs. Per-line pairing confines the
    /// damage to one line; global pairing loses every hash in the rest of the document.
    #[test]
    fn commit_like_hashes_confines_a_stray_prose_backtick_to_its_own_line() {
        let text = "A sentence with one unmatched ` backtick, outside any fence.\n\
                    codescout `experiments` @ `c7bdfd22`.\n";
        assert_eq!(
            commit_like_hashes(text),
            vec!["c7bdfd22".to_string()],
            "a stray backtick must corrupt at most its own line"
        );
    }

    /// A fix is not always one commit. The singular parser this replaced is what pushed an
    /// author into a table, which no check could read.
    #[test]
    fn structured_fix_pointers_returns_every_declared_pair_in_order() {
        let text = "## Fix provenance\n\n\
                    - **SHA:** `5a72304c` (`experiments`)\n\
                    - **patch-id:** `e9f8df63b911`\n\
                    - **SHA:** `4ffd2803` (`experiments`)\n\
                    - **patch-id:** `c6beb5f60c30`\n";
        assert_eq!(
            structured_fix_pointers(text),
            vec![
                ("5a72304c".to_string(), Some("e9f8df63b911".to_string())),
                ("4ffd2803".to_string(), Some("c6beb5f60c30".to_string())),
            ],
            "each patch-id must bind to the SHA above it, not to the first SHA in the file"
        );
    }

    /// A fenced block is a quotation, not a claim.
    ///
    /// The real declaration outside the fence is the control: without it, "return nothing"
    /// passes and the parser is silently disabled. Found by this parser reading a bug file's
    /// own worked example as a second declaration.
    /// docs/issues/archive/2026-08-26-structured-fix-pointers-reads-a-fenced-example-as-a-declaration.md
    #[test]
    fn structured_fix_pointers_ignores_a_fenced_worked_example() {
        let text = "## Fix provenance\n\n\
                    - **SHA:** `5a72304c` (`experiments`)\n\
                    - **patch-id:** `e9f8df63b911`\n\n\
                    Do not write it like the file this bug is about:\n\n\
                    ```\n\
                    - **SHA:** `deadbee0`\n\
                    - **patch-id:** `ffffffffffff`\n\
                    ```\n";
        assert_eq!(
            structured_fix_pointers(text),
            vec![("5a72304c".to_string(), Some("e9f8df63b911".to_string()))],
            "only the unfenced declaration counts — a quoted example must not be verified \
             as though the file claimed it"
        );
    }

    /// A backtick run SHORTER than the open fence is content, not a delimiter — the
    /// distinction a bare `starts_with` toggle cannot make. It flips on the inner run, is
    /// left inverted for the rest of the file, and silently skips every declaration below.
    ///
    /// The fixture is not exotic: quadruple fences exist in this corpus precisely because a
    /// worked example has to quote triple-fence syntax, which is what the sibling test
    /// `structured_fix_pointers_ignores_a_fenced_worked_example` teaches people to write.
    ///
    /// `src/librarian/statements.rs` already states the rule this pins — delegating to
    /// `FenceState` "rather than a hand-rolled toggle is required, not incidental".
    #[test]
    fn structured_fix_pointers_reads_a_declaration_after_a_quadruple_fenced_example() {
        let text = "````\n```\n````\n\n- **SHA:** `5a72304c` (`experiments`)\n\
                    - **patch-id:** `e9f8df63b911`\n";
        assert_eq!(
            structured_fix_pointers(text),
            vec![("5a72304c".to_string(), Some("e9f8df63b911".to_string()))],
            "a ``` inside a ```` block is content; a bare toggle flips on it and swallows \
             every declaration that follows"
        );
    }

    /// The bugs readme shows the provenance bullets with bare values; a bare pair reads as the
    /// backticked pair does, and a bare SHA followed by a backticked branch is not mistaken for
    /// the branch.
    #[test]
    fn structured_fix_pointers_reads_a_bare_pair_like_a_backticked_one() {
        let bare = "- **SHA:** f897457de (experiments)\n- **patch-id:** e9f8df63b911\n";
        let ticked = "- **SHA:** `f897457de` (`experiments`)\n- **patch-id:** `e9f8df63b911`\n";
        let want = vec![("f897457de".to_string(), Some("e9f8df63b911".to_string()))];
        assert_eq!(structured_fix_pointers(bare), want);
        assert_eq!(structured_fix_pointers(ticked), want);
        let mixed = "- **SHA:** f897457de (`experiments`)\n- **patch-id:** e9f8df63b911\n";
        assert_eq!(structured_fix_pointers(mixed), want);
    }

    /// Prose in a SHA slot is no pointer, and a fenced bare pair stays a quotation.
    #[test]
    fn structured_fix_pointers_ignores_bare_prose_and_a_fenced_bare_pair() {
        assert!(structured_fix_pointers("- **SHA:** n/a\n- **patch-id:** none\n").is_empty());
        assert!(structured_fix_pointers("- **SHA:** none (experiments)\n").is_empty());
        assert!(structured_fix_pointers("- **SHA:** abc12\n").is_empty());
        // A word of 7+ characters that is not hex is prose too: only the hex check rejects it.
        assert!(structured_fix_pointers("- **SHA:** pending (experiments)\n").is_empty());
        assert!(structured_fix_pointers(
            "- **SHA:** `f897457de`\n- **patch-id:** reconstructed from two commits\n"
        )
        .contains(&("f897457de".to_string(), None)));
        let fenced = "```\n- **SHA:** f897457de (experiments)\n- **patch-id:** e9f8df63b911\n```\n";
        assert!(structured_fix_pointers(fenced).is_empty());
    }

    /// A bare cross-repo pointer `<repo>:<hex>` is read as the backticked one is, and its bare
    /// patch-id attaches to it.
    #[test]
    fn structured_fix_pointers_reads_a_bare_cross_repo_pointer() {
        let bare = "- **SHA:** codex:fa2ac4d34cf81e4c935dc79224f15329d92f842f (main)\n- **patch-id:** e9f8df63b911\n";
        let want = vec![(
            "codex:fa2ac4d34cf81e4c935dc79224f15329d92f842f".to_string(),
            Some("e9f8df63b911".to_string()),
        )];
        assert_eq!(structured_fix_pointers(bare), want);
        // The prefix must be an identifier and the tail hex: prose with a colon is no pointer.
        assert!(structured_fix_pointers("- **SHA:** note:pending (x)\n").is_empty());
    }

    /// A backticked span counts only as the value itself, not any code span later in the
    /// line: prose followed by code is no pointer.
    #[test]
    fn structured_fix_pointers_ignores_a_code_span_that_follows_prose() {
        assert!(structured_fix_pointers("- **SHA:** none (`experiments`)\n").is_empty());
        let s = "- **SHA:** `f897457de`\n- **patch-id:** reconstructed — `git diff a..b`\n";
        assert_eq!(
            structured_fix_pointers(s),
            vec![("f897457de".to_string(), None)]
        );
    }

    /// The balanced file is the control. Without it, a check that fired on every
    /// markdown file in the catalog would pass this test.
    ///
    /// Measured 2026-09-01 before this check existed: 2 of 1259 markdown files under
    /// `docs/` left a fence open, so the finding is rare enough to be worth reading.
    #[tokio::test]
    async fn unterminated_fence_fires_only_where_a_fence_is_left_open() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "balanced",
            "open",
            "",
            "```\ncode\n```\n\nprose\n",
        );
        seed_live_bug(&cat, &root, "left-open", "open", "", "```\ncode\n\nprose\n");
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_unterminated_fence(&mut scope, &cat.conn).unwrap()
        };
        assert_eq!(v.len(), 1, "only the unterminated file fires: {v:#?}");
        assert_eq!(v[0].artifact_id.as_deref(), Some("left-open"));
    }

    /// A shorter run inside a longer fence is content, so a file using quadruple fences
    /// to quote triple-fence syntax is BALANCED and must stay silent. This is the same
    /// discrimination `structured_fix_pointers` needed, and the reason both delegate to
    /// `FenceState` rather than counting delimiters: a parity count of that file is odd.
    #[tokio::test]
    async fn unterminated_fence_is_silent_on_a_quadruple_fenced_example() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "quoted",
            "open",
            "",
            "````\n```\n````\n\nprose\n",
        );
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_unterminated_fence(&mut scope, &cat.conn).unwrap()
        };
        assert!(
            v.is_empty(),
            "three delimiters, odd parity, but the inner ``` is content — a parity \
             counter would report this file and be wrong: {v:#?}"
        );
    }

    /// The line is the whole remedy: it names where the invisible region begins, which is
    /// what a reader needs to find the stray delimiter in a file thousands of lines long.
    #[tokio::test]
    async fn unterminated_fence_names_the_line_the_silenced_region_starts_at() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        // `seed_live_bug` prefixes 5 lines of frontmatter + title before the body, so the
        // opener below is file line 8. Asserting the FILE line, not a body offset, is the
        // point — a reader opens the file, not the body.
        seed_live_bug(&cat, &root, "deep", "open", "", "intro\n\n```\ncode\n");
        let ctx = ctx_rooted_at(cat, &root);

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_unterminated_fence(&mut scope, &cat.conn).unwrap()
        };
        assert_eq!(v.len(), 1, "{v:#?}");
        assert!(
            v[0].detail.contains("line 10"),
            "detail must name the opener's FILE line (10), got: {}",
            v[0].detail
        );
    }
    #[tokio::test]
    async fn unterminated_fence_does_not_report_a_row_under_a_sibling_root() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling_root).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &sibling_root,
            "left-open",
            "open",
            "",
            "```\ncode\n\nprose\n",
        );
        let ctx = ctx_rooted_at(cat, &active_root);

        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let v = {
            let cat = ctx.catalog.lock();
            scan_unterminated_fence(&mut ds, &cat.conn).unwrap()
        };
        assert!(
            v.is_empty(),
            "the sibling-root row must not be reported: {v:#?}"
        );
        let scoped_out = ds
            .scoped_out()
            .get("unterminated_fence")
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            scoped_out.values().sum::<usize>(),
            1,
            "the sibling-root row must be COUNTED as scoped out, not silently dropped: \
             {scoped_out:?}"
        );
    }

    /// A second declared anchor must be verified too — checking only the first would leave
    /// it rotting exactly as if it had never been recorded.
    #[tokio::test]
    async fn archived_fix_sha_checks_every_declared_pointer_not_only_the_first() {
        let (_tmp, root, live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_archived_bug(
            &cat,
            &root,
            "two",
            &format!(
                "## Fix provenance\n\n\
                 - **SHA:** `{}` (`experiments`)\n\
                 - **patch-id:** `aaaabbbbcccc`\n\
                 - **SHA:** `deadbee` (`experiments`)\n\
                 - **patch-id:** `ddddeeeeffff`\n",
                &live[..8]
            ),
        );
        let ctx = ctx_rooted_at(cat, &root);

        let (v, health) = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_archived_fix_sha_unresolvable(&ctx, &mut scope, &cat.conn).unwrap()
        };
        assert_eq!(
            v.len(),
            1,
            "the live pointer passes, the dead one fires: {v:#?}"
        );
        assert!(v[0].detail.contains("deadbee"));
        assert!(
            v[0].detail.contains("ddddeeeeffff"),
            "and carries the SECOND pair's patch-id, not the first's: {}",
            v[0].detail
        );
        assert_eq!(health["scanned"], 1, "scanned counts files, not pointers");
    }

    /// The check exists because `containing_root` silently failed for every
    /// catalog row on Windows (WIN-30) while every other doctor check stayed
    /// green. So this asserts the exact spellings involved, not a synthetic pair:
    /// catalog rows are stored forward-slash + `//?/`-prefixed, while
    /// `current_project` supplies the native `\\?\` form.
    ///
    /// Before the `containing_root` fix this test fails — which is the point of
    /// having it. A version that only asserted the genuinely-outside case would
    /// have passed against the broken build.
    #[cfg(windows)]
    #[test]
    fn outside_managed_roots_accepts_catalog_spelling_of_a_contained_path() {
        let roots = vec![PathBuf::from(r"\\?\C:\Users\dev\work\codescout")];
        let contained = "//?/C:/Users/dev/work/codescout/docs/issues/a.md";

        assert!(
            check_outside_managed_roots("a1", contained, &roots).is_none(),
            "a row inside the active project must not be flagged merely because \
         the catalog and current_project spell the path differently"
        );
    }

    #[test]
    fn outside_managed_roots_flags_a_row_under_no_root() {
        #[cfg(windows)]
        let (roots, outside) = (
            vec![PathBuf::from(r"\\?\C:\Users\dev\work\codescout")],
            "//?/C:/Users/dev/work/other-repo/docs/a.md",
        );
        #[cfg(not(windows))]
        let (roots, outside) = (
            vec![PathBuf::from("/home/dev/work/codescout")],
            "/home/dev/work/other-repo/docs/a.md",
        );

        let v = check_outside_managed_roots("a1", outside, &roots).unwrap();
        assert_eq!(v.check, "abs_path_outside_managed_roots");
        assert_eq!(v.artifact_id.as_deref(), Some("a1"));
        // The detail must name the roots tried: a firing row is often just a
        // foreign workspace, and the reader needs to tell that from real drift
        // without re-deriving the root list.
        assert!(v.detail.contains("codescout"), "got: {}", v.detail);
        assert!(v.detail.contains("doc(move)"), "got: {}", v.detail);
    }

    /// A sibling sharing a name prefix is outside the root. Same boundary
    /// `containing_root` guards for `delete`; asserted here too so a regression
    /// in either place is caught where a reader would look for it.
    #[test]
    fn outside_managed_roots_respects_the_component_boundary() {
        #[cfg(windows)]
        let (roots, sibling) = (
            vec![PathBuf::from(r"\\?\C:\work\sub")],
            "//?/C:/work/subterfuge/docs/a.md",
        );
        #[cfg(not(windows))]
        let (roots, sibling) = (
            vec![PathBuf::from("/work/sub")],
            "/work/subterfuge/docs/a.md",
        );

        assert!(check_outside_managed_roots("a1", sibling, &roots).is_some());
    }

    /// No configured roots means no conclusion is available. Flagging every row
    /// would turn an unconfigured caller into a catalog-wide false alarm.
    #[test]
    fn outside_managed_roots_is_skipped_when_no_roots_are_configured() {
        let cat = Catalog::open_in_memory().unwrap();
        seed_artifact(&cat, "anywhere", "/somewhere/entirely/else/a.md");

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let (v, _) = scan_artifact_paths(&cat.conn, &[], &[], &mut ds).unwrap();
        assert!(
            !v.iter()
                .any(|x| x.check == "abs_path_outside_managed_roots"),
            "empty root list must skip the check, not flag every row"
        );
    }

    /// A relative `abs_path` is already reported by `abs_path_must_be_absolute`.
    /// It resolves under nothing, so without the gate it would also trip this
    /// check — one defect wearing two names, and a misleading violation count.
    #[test]
    fn outside_managed_roots_defers_to_the_absoluteness_check() {
        let cat = Catalog::open_in_memory().unwrap();
        seed_artifact(&cat, "bad-relative", "docs/issues/foo.md");

        #[cfg(windows)]
        let roots = vec![PathBuf::from(r"\\?\C:\Users\dev\work\codescout")];
        #[cfg(not(windows))]
        let roots = vec![PathBuf::from("/home/dev/work/codescout")];

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let (v, _) = scan_artifact_paths(&cat.conn, &roots, &[], &mut ds).unwrap();
        assert!(
            v.iter().any(|x| x.check == "abs_path_must_be_absolute"),
            "the gating check must still fire"
        );
        assert!(
            !v.iter()
                .any(|x| x.check == "abs_path_outside_managed_roots"),
            "a relative row must be reported once, by the absoluteness check only"
        );
    }

    /// Ruling 17, at the outside-roots check: the WORKLIST is the active
    /// developer's, the METRIC stays global.
    ///
    /// The discriminating pair — two rows, both outside every managed root, and
    /// only one of them is anyone's work. Before this split, `doctor` reported
    /// both: measured 2026-08-27 on a real machine, 401 of 516 findings were rows
    /// belonging to other workspaces, and the check's own hint called them
    /// EXPECTED while still emitting them.
    ///
    /// Paths are built from `temp_dir()` so they are platform-native on both
    /// Windows and unix — the point under test is the partition, not the path-form
    /// normalisation that `containing_root` owns (WIN-30).
    #[test]
    fn a_row_under_a_known_workspace_root_is_scoped_out_but_still_counted() {
        let cat = Catalog::open_in_memory().unwrap();
        let base = std::env::temp_dir();
        let active = base.join("cs-active");
        let sibling = base.join("cs-sibling");
        let orphan = base.join("cs-orphan");

        let p = |root: &std::path::Path, name: &str| {
            root.join("docs").join(name).to_string_lossy().into_owned()
        };
        seed_artifact(&cat, "mine", &p(&active, "a.md"));
        seed_artifact(&cat, "sib", &p(&sibling, "b.md"));
        seed_artifact(&cat, "orph", &p(&orphan, "c.md"));

        let roots = vec![active.clone()];
        let known = vec![sibling.clone()];
        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let (violations, scoped) = scan_artifact_paths(&cat.conn, &roots, &known, &mut ds).unwrap();

        let outside: Vec<&str> = violations
            .iter()
            .filter(|v| v.check == "abs_path_outside_managed_roots")
            .map(|v| v.path.as_str())
            .collect();

        // The row under a KNOWN workspace root leaves the worklist...
        assert_eq!(
            outside.len(),
            1,
            "only the orphan is anyone's work here; got {outside:?}"
        );
        assert!(
            outside[0].contains("cs-orphan"),
            "the surviving finding must be the orphan, not the sibling; got {outside:?}"
        );

        // ...and is NOT silently dropped. A metric that shrank with the worklist
        // would understate real cross-repo exposure, which is the false negative
        // the aggregate exists to prevent.
        assert_eq!(
            scoped.values().sum::<usize>(),
            1,
            "the scoped-out row must still be counted; got {scoped:?}"
        );
        assert!(
            scoped.keys().any(|k| k.contains("cs-sibling")),
            "counted under its own project root; got {scoped:?}"
        );
    }
    /// Task 7 (relevance exemption), 2026-09-09 review round 1, Important 5 (a
    /// coordinator finding, not the reviewer's): before this fix,
    /// `scan_artifact_paths`'s `known_elsewhere` branch counted a foreign row and
    /// `continue`d WITHOUT ever calling `scope.admit`, so a `known_elsewhere` row
    /// could never receive Task 7's relevance exemption no matter how relevant it
    /// was to the active project — pre-empting Task 7's whole premise for every
    /// row that reached this branch. `known_elsewhere_row_is_relevant` closes that
    /// gap, gated on BOTH halves of the user's own requirement (*"at most show
    /// problems in connections to other projects in an umbrella, and only if it
    /// affects the current project"*): cited from here, AND specifically an
    /// umbrella member (not `known_elsewhere` membership in general, which is
    /// strictly wider).
    ///
    /// Four rows probe all four quadrants of that 2x2, so a mutation collapsing
    /// either half of the AND to a no-op (or dropping the gate entirely) is
    /// caught: `relevant` (cited + umbrella member) must surface as a real
    /// violation; `member_not_cited` (umbrella member, not cited) and
    /// `cited_not_member` (cited, but its root is only `known_elsewhere` via the
    /// git_root union, not a declared umbrella member) must each stay silently
    /// counted; `neither` is the same fixture's control from the sibling test
    /// above, re-asserted here so this test does not depend on that one running
    /// first.
    #[test]
    fn known_elsewhere_row_relevant_to_active_project_via_umbrella_and_citation_surfaces_instead_of_being_scoped_out(
    ) {
        let cat = Catalog::open_in_memory().unwrap();
        let base = std::env::temp_dir();
        let active = base.join("cs-a5-active");
        let umbrella_member = base.join("cs-a5-umbrella-member");
        let other_known_root = base.join("cs-a5-other-known-root");

        let p = |root: &std::path::Path, name: &str| {
            root.join("docs").join(name).to_string_lossy().into_owned()
        };

        seed_artifact(&cat, "citer", &p(&active, "citer.md"));
        seed_artifact(&cat, "relevant", &p(&umbrella_member, "relevant.md"));
        seed_artifact(&cat, "member-not-cited", &p(&umbrella_member, "quiet.md"));
        seed_artifact(&cat, "cited-not-member", &p(&other_known_root, "quiet.md"));

        crate::librarian::catalog::links::insert(
            &cat,
            &crate::librarian::catalog::links::LinkRow {
                src_id: "citer".to_string(),
                dst_id: "relevant".to_string(),
                rel: crate::librarian::tools::link_scan::diff::CITES_REL.to_string(),
                created_at: 0,
            },
        )
        .unwrap();
        crate::librarian::catalog::links::insert(
            &cat,
            &crate::librarian::catalog::links::LinkRow {
                src_id: "citer".to_string(),
                dst_id: "cited-not-member".to_string(),
                rel: crate::librarian::tools::link_scan::diff::CITES_REL.to_string(),
                created_at: 0,
            },
        )
        .unwrap();

        let cp = std::sync::Arc::new(crate::librarian::current_project::CurrentProject {
            abs_path: active.clone(),
            git_root: active.clone(),
            main_root: None,
            umbrella: Some("team".to_string()),
        });
        let ctx = TestToolContextBuilder::new(cat)
            .with_current_project(cp)
            .with_umbrellas(vec![crate::librarian::workspace::Umbrella {
                name: "team".to_string(),
                members: vec![umbrella_member.clone()],
            }])
            .build();

        let roots = vec![active.clone()];
        let known = vec![umbrella_member.clone(), other_known_root.clone()];
        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let cat = ctx.catalog.lock();
        let (violations, scoped) = scan_artifact_paths(&cat.conn, &roots, &known, &mut ds).unwrap();

        let outside: std::collections::BTreeSet<&str> = violations
            .iter()
            .filter(|v| v.check == "abs_path_outside_managed_roots")
            .map(|v| v.path.as_str())
            .collect();

        assert!(
            outside.iter().any(|p| p.contains("relevant.md")),
            "cited-from-here AND umbrella-member row must surface as a real violation, not be silently counted; got {outside:?}"
        );
        assert!(
            !outside.iter().any(|p| p.contains("quiet.md")),
            "neither half-satisfying row may surface; got {outside:?}"
        );

        let scoped_total: usize = scoped.values().sum();
        assert_eq!(
            scoped_total, 2,
            "only the two half-satisfying rows (member-not-cited, cited-not-member) stay counted, not the relevant one; got {scoped:?}"
        );
    }

    /// The escape hatch stays open: an empty `known_elsewhere` reproduces the
    /// pre-split behaviour exactly. Without this, a caller that cannot compute the
    /// known-roots set (no umbrella, no commits rows) would silently lose the
    /// check rather than fall back to reporting everything.
    #[test]
    fn empty_known_elsewhere_reports_every_outside_row_as_before() {
        let cat = Catalog::open_in_memory().unwrap();
        let base = std::env::temp_dir();
        let active = base.join("cs-active2");
        let sibling = base.join("cs-sibling2");
        seed_artifact(
            &cat,
            "sib",
            &sibling.join("docs").join("b.md").to_string_lossy(),
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let (violations, scoped) = scan_artifact_paths(&cat.conn, &[active], &[], &mut ds).unwrap();
        assert_eq!(
            violations
                .iter()
                .filter(|v| v.check == "abs_path_outside_managed_roots")
                .count(),
            1,
            "with no known-elsewhere roots the row is reported, not scoped"
        );
        assert!(scoped.is_empty(), "nothing to scope out; got {scoped:?}");
    }

    /// The emitted violation list is capped for this check, but `summary.by_check`
    /// must still report the true total and the hint must say what was dropped.
    /// A report that silently truncates findings reads as "only 10 rows affected",
    /// which is the same class of misleading-green this check exists to prevent.
    #[tokio::test]
    async fn outside_managed_roots_caps_the_list_but_not_the_count() {
        let cat = Catalog::open_in_memory().unwrap();
        let (_tmp, outside, project) = worktree_session();
        // 25 rows under no managed root — comfortably past the 10-row sample.
        for i in 0..25 {
            seed_artifact(
                &cat,
                &format!("far-{i}"),
                &format!("{outside}/repo/doc-{i}.md"),
            );
        }
        let ctx = worktree_ctx(cat, project);

        let report = call(&ctx, json!({})).await.unwrap();

        let emitted = report["violations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["check"] == "abs_path_outside_managed_roots")
            .count();
        assert_eq!(
            emitted, 10,
            "emitted list must be capped at the sample size"
        );

        assert_eq!(
            report["summary"]["by_check"]["abs_path_outside_managed_roots"],
            json!(25),
            "summary must report every violation, not just the emitted sample"
        );

        let hint = report["catalog_health"]["hint"]
            .as_str()
            .unwrap_or_default();
        assert!(
            hint.contains("15 elided"),
            "the hint must name what was dropped; got: {hint}"
        );
    }

    /// Collect the emitted outside-roots paths from a report, in report order.
    fn outside_paths(report: &Value) -> Vec<String> {
        report["violations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["check"] == "abs_path_outside_managed_roots")
            .map(|v| v["path"].as_str().unwrap().to_string())
            .collect()
    }

    /// A session in a linked worktree of an opted-in repository: the session's project spans the
    /// worktree and its main checkout (`Scope::Project`), and the main checkout is no managed
    /// root, so a row under it lies inside the scope and outside every managed root. Returns the
    /// temp dir, the main checkout's path (for the catalog's rows) and the session's project.
    fn worktree_session() -> (
        tempfile::TempDir,
        String,
        crate::librarian::current_project::CurrentProject,
    ) {
        let (tmp, main, _worktree, project) =
            crate::librarian::derived::testkit::linked_worktree(&[]);
        (tmp, main.to_string_lossy().into_owned(), project)
    }

    /// The context of [`worktree_session`]'s `project`, reading derived, in an umbrella that keeps
    /// the main checkout's old rows (E6b-R18): `abs_path_outside_managed_roots` reports a row
    /// under the main checkout.
    fn worktree_ctx(
        cat: Catalog,
        project: crate::librarian::current_project::CurrentProject,
    ) -> ToolContext {
        let main = project.main_root.clone().unwrap();
        TestToolContextBuilder::new(cat)
            .with_umbrellas(crate::librarian::tools::testfixture::rows_kept_umbrella(
                &main,
            ))
            .with_current_project(std::sync::Arc::new(project))
            .build()
    }

    /// Seed `n` outside-roots rows spread over two projects of the main checkout of
    /// [`worktree_session`] and return the temp dir, the ctx, and the main checkout's path.
    fn ctx_with_outside_rows(n: usize) -> (tempfile::TempDir, ToolContext, String) {
        let cat = Catalog::open_in_memory().unwrap();
        let (tmp, outside, project) = worktree_session();
        for i in 0..n {
            let project = if i % 2 == 0 { "alpha" } else { "beta" };
            seed_artifact(
                &cat,
                &format!("far-{i}"),
                // Zero-padded so lexical order is also numeric order, which keeps
                // the paging assertions readable.
                &format!("{outside}/{project}/docs/doc-{i:03}.md"),
            );
        }
        let ctx = worktree_ctx(cat, project);
        (tmp, ctx, outside)
    }

    /// The elided rows must be reachable. Before this, `doctor` announced N
    /// elided violations and exposed no parameter that could return any of them,
    /// while the hint instructed the reader to inspect exactly those rows.
    /// docs/issues/archive/2026-08-08-doctor-outside-roots-sample-is-unranked-and-unreachable.md
    #[tokio::test]
    async fn outside_managed_roots_limit_reaches_every_elided_row() {
        let (_tmp, ctx, _outside) = ctx_with_outside_rows(25);

        let capped = call(&ctx, json!({})).await.unwrap();
        assert_eq!(outside_paths(&capped).len(), 10, "default sample");

        let full = call(&ctx, json!({"limit": 25})).await.unwrap();
        assert_eq!(
            outside_paths(&full).len(),
            25,
            "limit must reach every row the summary counts"
        );
        // Task 7 added an unrelated hint source (`cross_root_cites_edges`'s zero-case
        // remedy) that fires unconditionally whenever no cites edge crosses this scope's
        // root boundary — true of this fixture, which seeds no cites edges at all. So
        // `catalog_health.hint` is no longer empty in the nothing-elided case; asserting
        // total emptiness would be a per-member claim (elision reachability) checked
        // against an aggregate (every hint source combined) — exactly the anti-pattern
        // this repo's own testing discipline warns against. What this test is actually
        // about is that the ELISION hint specifically does not fire once `limit` reaches
        // every row — so assert its absence by content, the same way
        // `outside_roots_by_project_counts_elided_rows_too` asserts its PRESENCE by
        // content below.
        let hint = full["catalog_health"]["hint"].as_str().unwrap_or_default();
        assert!(
            !hint.contains("elided"),
            "nothing elided means no elision hint: {hint}"
        );
    }

    /// `offset` pages through the remainder, and the pages partition the set:
    /// no row appears twice, none is skipped. This is only meaningful because
    /// `scan_artifact_paths` orders by `abs_path` — paging an unordered set
    /// would silently repeat and drop rows.
    #[tokio::test]
    async fn outside_managed_roots_offset_pages_without_gaps_or_repeats() {
        let (_tmp, ctx, _outside) = ctx_with_outside_rows(25);

        let mut paged: Vec<String> = Vec::new();
        for page in 0..3 {
            let report = call(&ctx, json!({"limit": 10, "offset": page * 10}))
                .await
                .unwrap();
            paged.extend(outside_paths(&report));
        }

        let all = outside_paths(&call(&ctx, json!({"limit": 25})).await.unwrap());
        assert_eq!(
            paged, all,
            "three pages must reconstruct the full set in order"
        );

        let unique: std::collections::BTreeSet<&String> = paged.iter().collect();
        assert_eq!(unique.len(), 25, "no row may appear on two pages");
    }

    /// The window must be the same window on every call. An unordered SELECT
    /// returns a planner-dependent prefix, so which rows appeared could change
    /// after a VACUUM or a new index with no content change at all.
    #[tokio::test]
    async fn outside_managed_roots_sample_is_ordered_and_repeatable() {
        let (_tmp, ctx, _outside) = ctx_with_outside_rows(25);

        let first = outside_paths(&call(&ctx, json!({})).await.unwrap());
        let second = outside_paths(&call(&ctx, json!({})).await.unwrap());
        assert_eq!(first, second, "repeated calls must return the same window");

        let mut sorted = first.clone();
        sorted.sort();
        assert_eq!(first, sorted, "rows must be emitted in abs_path order");
    }

    /// Every row is accounted for by project even when most are elided, so an
    /// alphabetically-ordered window (which clusters in whichever project sorts
    /// first) still tells the reader the whole shape.
    #[tokio::test]
    async fn outside_roots_by_project_counts_elided_rows_too() {
        let (_tmp, ctx, outside) = ctx_with_outside_rows(25);
        let report = call(&ctx, json!({})).await.unwrap();

        let by_project = &report["catalog_health"]["outside_roots_by_project"];
        assert_eq!(
            by_project[format!("{outside}/alpha")],
            json!(13),
            "even indices"
        );
        assert_eq!(
            by_project[format!("{outside}/beta")],
            json!(12),
            "odd indices"
        );

        let counted: u64 = by_project
            .as_object()
            .unwrap()
            .values()
            .map(|v| v.as_u64().unwrap())
            .sum();
        assert_eq!(
            counted, 25,
            "the aggregate must partition the true total, not the shown sample"
        );

        // The emitted sample really is clustered — which is exactly why the
        // aggregate has to exist.
        let shown = outside_paths(&report);
        assert!(!shown.is_empty(), "the window has rows: {report:#}");
        assert!(
            shown
                .iter()
                .all(|p| p.starts_with(&format!("{outside}/alpha"))),
            "alphabetical order clusters the window: {shown:?}"
        );
    }
    /// Fourteen distinct outside-managed-roots project roots, each with a DISTINCT
    /// row count (root `k` gets `k + 1` rows, total 105), under an ACTIVE current
    /// project at the default scope, `Scope::Project`: every row lies outside the project, so
    /// the display collapses. `ctx_with_outside_rows` cannot exercise this: it spreads every
    /// row over exactly two projects regardless of `n`, so `outside_roots_by_project` never
    /// exceeds the display limit there.
    fn ctx_with_many_outside_roots() -> (tempfile::TempDir, ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        let ctx =
            seed_many_outside_roots(checkout_ctx(Catalog::open_in_memory().unwrap(), tmp.path()));
        (tmp, ctx)
    }

    fn seed_many_outside_roots(ctx: ToolContext) -> ToolContext {
        for root_idx in 0..14usize {
            let count = root_idx + 1;
            for row in 0..count {
                seed_artifact(
                    &ctx.catalog.lock(),
                    &format!("outside-{root_idx:02}-{row:02}"),
                    &format!("/elsewhere/root{root_idx:02}/docs/doc-{row:02}.md"),
                );
            }
        }
        ctx
    }

    /// R3 (Task 8): a collapse must pick the top N BY ROW COUNT, not merely
    /// truncate to N entries — `shown.len() <= 10` alone would pass a collapse
    /// that keeps the lexically-first ten instead of the highest-count ten.
    /// Every root here has a distinct count, so a mis-ordered collapse is
    /// visible: it would either include `/elsewhere/root00` (count 1, the
    /// lowest) or omit one of the genuinely-highest roots. **The per-root loop
    /// below is what catches a collapse that loses rows rather than merely
    /// reordering them** — it asserts each of the ten expected keys is present
    /// with its exact expected value, which alone fully pins `by_project` (its
    /// length is separately asserted to be exactly 10, so ten verified
    /// key/value pairs leave no room for a substituted or dropped row). A
    /// trailing `shown_rows + elided_rows == outside_roots_total` arithmetic
    /// check used to close this test (2026-09-09 whole-branch review round 2,
    /// Minor 2) but was deleted as tautological: with every summand already
    /// pinned to a literal by the assertions above it (`outside_roots_total`
    /// to 105, `outside_rows_elided` to 10, and each of the ten displayed
    /// roots' value individually), the sum identity holds as pure arithmetic
    /// and cannot fail as a consequence of anything this test does not already
    /// check — it read as a production-behavior guard while actually
    /// re-deriving a fact already proven above it.
    #[tokio::test]
    async fn outside_roots_by_project_collapses_to_the_top_ten_by_count() {
        let (_tmp, ctx) = ctx_with_many_outside_roots();
        let report = call(&ctx, json!({})).await.unwrap();
        let health = &report["catalog_health"];

        assert_eq!(
            health["outside_roots_total"],
            json!(105),
            "outside_roots_total is the exact global sum — 1+2+...+14"
        );

        let by_project = health["outside_roots_by_project"].as_object().unwrap();
        assert_eq!(
            by_project.len(),
            10,
            "the display collapses to the top 10 roots below scope=all: {by_project:#?}"
        );
        assert_eq!(health["outside_roots_shown"], json!(10));
        // Indexed from `report` rather than the `health` binding so this one condition
        // names BOTH segments of the path the caller reads. `cap_probe.rs`'s row
        // `doctor.outside_roots_display` cites this test for marker
        // `JsonPath("$.catalog_health.outside_roots_elided")`, and
        // `probed_rows_cite_a_real_test` requires every dot-separated segment to appear
        // together on ONE assertion's condition line — deliberately, so a marker cannot
        // be certified by two assertions that each mention half of it. Re-binding this to
        // `health[...]` would leave the row green here and red in that gate.
        assert_eq!(
            report["catalog_health"]["outside_roots_elided"],
            json!(4),
            "14 roots seeded, 10 shown, 4 elided"
        );
        assert_eq!(
            health["outside_rows_elided"],
            json!(10),
            "the 4 lowest-count roots (1+2+3+4 rows) are the ones elided"
        );

        // Exactly the top ten BY COUNT — roots with counts 5..=14 (root04..root13) —
        // never the first ten found by some other order.
        for root_idx in 4..14usize {
            let key = format!("/elsewhere/root{root_idx:02}");
            assert_eq!(
                by_project.get(&key).and_then(Value::as_u64),
                Some((root_idx + 1) as u64),
                "root{root_idx:02} (count {}) must be displayed: {by_project:#?}",
                root_idx + 1
            );
        }
        // The lowest-count root must be the one omitted, not merely SOME root —
        // this is what a lexical (rather than by-count) collapse would get wrong,
        // since "/elsewhere/root00" sorts FIRST.
        assert!(
            !by_project.contains_key("/elsewhere/root00"),
            "the lowest-count root (count 1) must be elided, not displayed: {by_project:#?}"
        );
    }

    /// docs/PROGRESSIVE_DISCOVERABILITY.md § Pattern 1: an overflow hint must
    /// name at least one parameter WITH a usable value. The old hint named none,
    /// because none existed.
    #[tokio::test]
    async fn outside_managed_roots_hint_names_a_parameter_that_reaches_the_rest() {
        let (_tmp, ctx, _outside) = ctx_with_outside_rows(25);
        let report = call(&ctx, json!({})).await.unwrap();
        let hint = report["catalog_health"]["hint"]
            .as_str()
            .unwrap_or_default();

        assert!(
            hint.contains("limit=25"),
            "hint must name limit with the value that returns everything; got: {hint}"
        );
        assert!(
            hint.contains("offset=10"),
            "hint must name the next page's offset; got: {hint}"
        );
        assert!(
            hint.contains("outside_roots_by_project"),
            "hint must still name outside_roots_by_project as the caveat that it may not \
             show every root below scope=all — outside_roots_total is the field that \
             actually accounts for the elided rows; got: {hint}"
        );
        assert!(
            hint.contains("15 elided"),
            "the elision must still be announced; got: {hint}"
        );
    }

    #[test]
    fn outside_roots_group_uses_the_project_prefix_before_docs() {
        assert_eq!(
            outside_roots_group("/home/u/work/proj/docs/trackers/x.md"),
            "/home/u/work/proj"
        );
        // Only the FIRST docs component splits, so a nested docs/ dir does not
        // re-split and fragment one project into many groups.
        assert_eq!(
            outside_roots_group("/home/u/work/proj/docs/manual/docs/y.md"),
            "/home/u/work/proj"
        );
    }

    #[test]
    fn outside_roots_group_falls_back_to_the_parent_without_a_docs_component() {
        assert_eq!(
            outside_roots_group("/home/u/agents/system/crash/root_cause.md"),
            "/home/u/agents/system/crash"
        );
    }

    /// The group key must stay in the forward-slash form the catalog stores.
    ///
    /// The bug: this routed through `PathBuf::push`, which renders with the HOST
    /// separator, so on Windows a forward-slash catalog row came back as
    /// `C:\work\proj` — a string that is not a prefix of the row it was derived
    /// from. The catalog stores forward-slash form on every platform (see
    /// `util::fs::to_forward_slash`), so the key derived from a row has to as well.
    ///
    /// Honest about its reach: on POSIX the old and new implementations agree on
    /// every well-formed row, because `Path` already separates on `/` here. This is
    /// a characterization test locally and only discriminates when run on Windows —
    /// which is exactly where the bug lived, and where nothing else was watching.
    ///
    /// BUG docs/issues/archive/2026-08-19-doctor-outside-roots-group-rewrites-posix-paths-with-backslashes.md
    #[test]
    fn outside_roots_group_keeps_the_forward_slash_form_the_catalog_stores() {
        for row in [
            "C:/work/proj/docs/trackers/x.md",
            "C:/work/proj/notes/x.md",
            "/home/u/work/proj/docs/trackers/x.md",
        ] {
            let group = outside_roots_group(row);
            assert!(
                !group.contains('\\'),
                "group key must stay forward-slash on every host: {row} -> {group}"
            );
            assert!(
                row.starts_with(&group),
                "group key must be a prefix of the row it groups: {row} -> {group}"
            );
        }

        // A drive-lettered row splits on its first `docs` component exactly like a
        // POSIX one, and falls back to the parent when there is none.
        assert_eq!(
            outside_roots_group("C:/work/proj/docs/trackers/x.md"),
            "C:/work/proj"
        );
        assert_eq!(
            outside_roots_group("C:/work/proj/notes/x.md"),
            "C:/work/proj/notes"
        );
    }

    /// `summary.total` must partition `summary.by_check`. Both sit in the same
    /// object and `total` is the headline number a reader takes first.
    ///
    /// This is the INVARIANT half of the pair;
    /// `outside_managed_roots_caps_the_list_but_not_the_count` above is the
    /// member half, and neither substitutes for the other. A member assertion
    /// on `by_check` stays green while `total` alone is read from the truncated
    /// vector — which is exactly how that regression shipped here, and before
    /// it in the audit-doc-refs counters
    /// (`docs/issues/archive/2026-08-06-audit-doc-refs-gate-is-nondeterministic.md`).
    #[tokio::test]
    async fn summary_total_partitions_by_check() {
        let cat = Catalog::open_in_memory().unwrap();
        let (_tmp, outside, project) = worktree_session();
        // Past the 10-row sample, so the truncation branch actually runs.
        for i in 0..25 {
            seed_artifact(
                &cat,
                &format!("far-{i}"),
                &format!("{outside}/repo/doc-{i}.md"),
            );
        }
        let ctx = worktree_ctx(cat, project);

        let report = call(&ctx, json!({})).await.unwrap();

        let total = report["summary"]["total"].as_u64().unwrap();
        let shown = report["summary"]["shown"].as_u64().unwrap();
        let summed: u64 = report["summary"]["by_check"]
            .as_object()
            .unwrap()
            .values()
            .map(|v| v.as_u64().unwrap())
            .sum();

        assert_eq!(
            total, summed,
            "summary.total must equal the sum of summary.by_check; \
             total={total}, sum(by_check)={summed}"
        );
        assert_eq!(
            shown,
            report["violations"].as_array().unwrap().len() as u64,
            "summary.shown must equal the emitted violation count"
        );

        // Guard the guard: if the fixture ever stops tripping the cap, the
        // assertions above hold trivially and prove nothing about truncation.
        assert!(
            total > shown,
            "fixture must exceed the emitted cap or this test cannot fail; \
             total={total}, shown={shown}"
        );
    }

    /// A remedy states its rule inline; it never points at a section of a guide.
    ///
    /// `tracker-conventions` is one small guide with two sections (`Citing`, `Two entry lines
    /// the server reads`); the sections the remedies below used to cite (`Entry headings`,
    /// `Compaction and archival`) no longer exist, and a doctor result is read by an agent
    /// that cannot follow a pointer to nowhere. Every message that used to carry one is
    /// built here on the fixture that reaches it: `non_terminal_status_with_fix_anchor`,
    /// `entry_defined_twice` and `cited_prefix_with_no_definer`.
    ///
    /// Each message is asserted on twice: no `§` and no `get_guide(` (the pointer is gone),
    /// and a phrase only its own remedy carries is present (the rule stands inline, it was
    /// not just deleted). The phrase is not one the message repeats elsewhere, or deleting
    /// the remedy would leave the assert green.
    #[tokio::test]
    async fn doctor_remedies_cite_no_guide_section() {
        let tmp = tempfile::tempdir().unwrap();
        let mut details: Vec<(&str, String, &str)> = Vec::new();

        // entry_defined_twice: one heading allocated twice.
        let dup = tmp.path().join("dup.md");
        std::fs::write(
            &dup,
            "---\nentry_prefix: [BL]\n---\n# L\n\n## BL-1 — first\n\ntext\n\n## BL-1 — second\n",
        )
        .unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_artifact(
            &cat,
            "dup",
            &crate::util::fs::RepoPath::from(dup.as_path()).into_string(),
        );
        let v = {
            let mut ds = scope::DoctorScope::new(
                super::super::scope::Scope::All,
                &unscoped_ctx(),
                &unscoped_conn(),
            )
            .unwrap();
            scan_entry_defined_twice(&mut ds, &cat.conn).unwrap()
        };
        assert_eq!(v.len(), 1, "{v:?}");
        details.push((
            "entry_defined_twice",
            v[0].detail.clone(),
            "give the LATER entry a fresh id",
        ));

        // cited_prefix_with_no_definer: a prefix cited in two files that nothing defines.
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "a",
            &tmp.path().join("a.md"),
            "See T-1 and T-2 for the plan.\n",
        );
        seed_ledger(
            &cat,
            "b",
            &tmp.path().join("b.md"),
            "T-1 is still open; so is T-3.\n",
        );
        let v = {
            let mut ds = scope::DoctorScope::new(
                super::super::scope::Scope::All,
                &unscoped_ctx(),
                &unscoped_conn(),
            )
            .unwrap();
            scan_cited_prefix_with_no_definer(&mut ds, &cat.conn).unwrap()
        };
        assert_eq!(v.len(), 1, "{v:?}");
        details.push((
            "cited_prefix_with_no_definer",
            v[0].detail.clone(),
            "Either define the namespace",
        ));

        // non_terminal_status_with_fix_anchor.
        let (_tmp2, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "anchored",
            "open",
            "",
            &declared_fix_provenance(),
        );
        let ctx = ctx_rooted_at(cat, &root);
        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_non_terminal_status_with_fix_anchor(&mut scope, &cat.conn).unwrap()
        };
        assert_eq!(v.len(), 1, "{v:?}");
        details.push((
            "non_terminal_status_with_fix_anchor",
            v[0].detail.clone(),
            "`- **SHA:**`",
        ));

        for (name, detail, own_remedy) in &details {
            assert!(
                !detail.contains('§') && !detail.contains("get_guide("),
                "{name} points at a guide section instead of stating its rule: {detail}"
            );
            assert!(
                detail.contains(own_remedy),
                "{name} must carry its own remedy ({own_remedy:?}) inline: {detail}"
            );
        }
    }

    // ---- scan_cited_prefix_with_no_definer -----------------------------------------------

    /// Regression for docs/issues/archive/2026-08-26-cited-prefix-with-no-definer-is-invisible.md:
    /// a prefix with zero definers repo-wide is not a *broken* citation in the resolver's
    /// terms (it is not a citation candidate at all), so it landed in neither `link_scan`'s
    /// dangling/ambiguous buckets nor either existing `doctor` check. Both of those key off
    /// entries a ledger already claims; this one has to start from the citation graph itself.
    #[test]
    fn cited_prefix_with_no_definer_fires_above_threshold() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "a",
            &tmp.path().join("a.md"),
            "See T-1 and T-2 for the plan.\n",
        );
        seed_ledger(
            &cat,
            "b",
            &tmp.path().join("b.md"),
            "T-1 is still open; so is T-3.\n",
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_cited_prefix_with_no_definer(&mut ds, &cat.conn).unwrap();
        assert_eq!(v.len(), 1, "{v:?}");
        assert_eq!(v[0].check, "cited_prefix_with_no_definer");
        assert!(
            v[0].detail.contains('T') && v[0].detail.contains('4'),
            "must name the prefix and the citation count (4: T-1 twice, T-2, T-3): {}",
            v[0].detail
        );
        assert!(
            v[0].detail.contains("a.md") && v[0].detail.contains("b.md"),
            "must name the citing files: {}",
            v[0].detail
        );
        // Remedy SHAPE, not prose: the message must still name the third remedy. Its two
        // older remedies both damage an externally-owned namespace (measured −1 finding, +6
        // dangling), so a message offering only those sends that reader somewhere harmful.
        assert!(
            v[0].detail.contains("external_prefix"),
            "must offer the external-namespace remedy beside the two ledger ones: {}",
            v[0].detail
        );
    }

    /// Below the citation-count threshold, stay silent — the guard against the false
    /// positive the guide already warns about for ledger inference (a design doc quoting
    /// `## R-4` in prose is not a namespace).
    #[test]
    fn cited_prefix_with_no_definer_is_silent_below_threshold() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "a",
            &tmp.path().join("a.md"),
            "One passing mention of T-1.\n",
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_cited_prefix_with_no_definer(&mut ds, &cat.conn)
                .unwrap()
                .is_empty(),
            "a single incidental citation must not fire"
        );
    }

    /// DISPERSION, not volume: a prefix whose citations are spread roughly one per file is an
    /// incidental technical term (`UTF-8`, `SHA-256`, `RFC-7396`), and a real ledger namespace
    /// clusters instead. Measured 2026-09-01 across all 14 live findings on this repo: gating on
    /// `files / cites >= 0.8` suppressed 6 of 8 noise prefixes and lost **zero** real ones.
    /// docs/issues/archive/2026-09-01-citation-volume-gate-selects-for-the-prose-it-excludes.md
    ///
    /// **Both directions are in ONE fixture on purpose.** The suppression half alone is monotone
    /// under "the check does nothing" and would pass against a stub that returns `vec![]`; the
    /// clustered prefix is what makes this a discriminator rather than a control. Both clear
    /// `MIN_CITATIONS` and `MIN_FILES`, so neither is decided by a pre-existing gate — mutate
    /// either count below its floor and this test stops testing dispersion at all.
    #[test]
    fn cited_prefix_with_no_definer_suppresses_a_scattered_prefix_but_keeps_a_clustered_one() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();

        // Scattered: 4 citations across 4 files == 1.00 files/cites. Incidental-term shape.
        // Clustered: 6 citations across 2 files == 0.33. Ledger-namespace shape.
        for (i, name) in ["s1", "s2", "s3", "s4"].iter().enumerate() {
            let body = if i < 2 {
                // The two clustered files carry BOTH prefixes, so the scattered one cannot be
                // suppressed merely by living in different files from the clustered one.
                "Encoded as UT-8 here. See CL-1, CL-2 and CL-3.\n".to_string()
            } else {
                "A passing mention of UT-8.\n".to_string()
            };
            seed_ledger(&cat, name, &tmp.path().join(format!("{name}.md")), &body);
        }

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_cited_prefix_with_no_definer(&mut ds, &cat.conn).unwrap();
        let prefixes: Vec<&str> = v
            .iter()
            .map(|x| {
                if x.detail.contains("`CL-") {
                    "CL"
                } else {
                    "UT"
                }
            })
            .collect();

        assert!(
            prefixes.contains(&"CL"),
            "a clustered prefix (6 cites / 2 files) must still be reported: {v:?}"
        );
        assert!(
            !prefixes.contains(&"UT"),
            "a prefix cited once per file across 4 files is an incidental term, not a namespace: {v:?}"
        );
        assert_eq!(v.len(), 1, "exactly one finding expected: {v:?}");
    }

    /// PINS the dispersion constant from both sides. The test above proves the gate EXISTS —
    /// it is the sole killer of "gate removed" — but it does not pin the number the gate
    /// introduces, and those are different claims.
    ///
    /// Measured by `codescout-09` on 2026-09-01 via mutation, and confirmed by arithmetic over
    /// this module's fixture ratios (`CL` 0.33, `T-N` 0.50, `ZZ-N` 0.667, `UT-N` 1.00): before
    /// this test, the shipped 0.8 could be moved anywhere in **(0.667, 1.0]** with a fully green
    /// suite. The only thing holding the lower end was `cited_prefix_reports_only_the_active_
    /// projects_citers`, whose purpose is project SCOPING and whose 3-cites/2-files ratio is
    /// incidental to it — so a tidy-up giving `ZZ-N` another citation (making it read more like
    /// a real ledger) would have kept that test green and silently removed the last guard.
    ///
    /// Two cases bracket the constant tightly, and each dies in the opposite direction:
    ///   * `LO-N` — 4 citations across 3 files == 0.75, just UNDER. Must still be reported;
    ///     this fails if the threshold is lowered (0.7 suppresses it).
    ///   * `HI-N` — 5 citations across 4 files == 0.80, exactly AT. Must be suppressed, which
    ///     also pins the comparison as `>=` rather than `>`; this fails if the threshold is
    ///     raised (0.9 keeps it).
    ///
    /// Together they admit only (0.75, 0.80]. Both clear `MIN_CITATIONS` and `MIN_FILES`, so
    /// neither outcome is decided by a pre-existing gate.
    #[test]
    fn cited_prefix_dispersion_threshold_is_pinned_from_both_sides() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();

        // LO: f1..f3 -> 4 cites / 3 files = 0.75. HI: f1..f4 -> 5 cites / 4 files = 0.80.
        for (name, body) in [
            ("f1", "LO-1 and LO-2. HI-1 and HI-2.\n"),
            ("f2", "LO-3. HI-3.\n"),
            ("f3", "LO-4. HI-4.\n"),
            ("f4", "HI-5.\n"),
        ] {
            seed_ledger(&cat, name, &tmp.path().join(format!("{name}.md")), body);
        }

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_cited_prefix_with_no_definer(&mut ds, &cat.conn).unwrap();
        let reported = |p: &str| v.iter().any(|x| x.detail.contains(&format!("`{p}-N`")));

        assert!(
            reported("LO"),
            "0.75 is under the 0.80 threshold and must still be reported — this assertion is \
         what fails if DISPERSION_DEN/NUM is lowered: {v:?}"
        );
        assert!(
            !reported("HI"),
            "0.80 is exactly at the threshold and must be suppressed, which also pins the \
         comparison as `>=` rather than `>` — this assertion is what fails if the \
         threshold is raised: {v:?}"
        );
    }

    /// A prefix defined anywhere in the corpus is `link_scan`'s territory (resolved or
    /// dangling), not this check's — even when the citing file itself defines nothing.
    #[test]
    fn cited_prefix_with_no_definer_is_silent_when_prefix_is_defined_elsewhere() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "ledger",
            &tmp.path().join("ledger.md"),
            "## T-1 — the only one\n",
        );
        seed_ledger(
            &cat,
            "a",
            &tmp.path().join("a.md"),
            "T-1 and T-99 both come up here, alongside T-100.\n",
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_cited_prefix_with_no_definer(&mut ds, &cat.conn)
                .unwrap()
                .is_empty(),
            "T is a known prefix (T-1 is defined), so T-99/T-100 dangle -- link_scan's job, \
         not this check's"
        );
    }

    /// A ledger that DECLARES `entry_prefix` but defines nothing is `ledger_defines_nothing`'s
    /// finding, not this one's -- double-reporting the same underlying namespace under two
    /// check names would be noise, not signal.
    #[test]
    fn cited_prefix_with_no_definer_is_silent_when_prefix_is_declared() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "ledger",
            &tmp.path().join("ledger.md"),
            "---\nentry_prefix: T\n---\n\n# Queue\n\nNo headings yet.\n",
        );
        seed_ledger(
            &cat,
            "a",
            &tmp.path().join("a.md"),
            "T-1, T-2, and T-3 are all still pending.\n",
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_cited_prefix_with_no_definer(&mut ds, &cat.conn)
                .unwrap()
                .is_empty(),
            "T is declared, so it's a known-but-empty namespace -- ledger_defines_nothing's \
         territory"
        );
    }

    /// A prefix DECLARED external (`external_prefix: {TC: <path>}`) is silent — but only while
    /// the named authority still holds it. That is the third state the two remedies above cannot
    /// represent: alive and authoritative somewhere the resolver does not read (`TC-N` is owned
    /// by `scripts/tc-suites/legacy-natural.json`). Both prescribed remedies damage it — defining
    /// headings measured −1 finding, +6 dangling citations.
    /// docs/issues/archive/2026-09-04-a-namespace-owned-outside-the-corpus-cannot-declare-itself.md
    ///
    /// Load-bearing fixture details, each named so a tidy-up cannot silently remove it:
    ///   * `CL` is cited in the SAME files and declares nothing. It must still fire, which is
    ///     what makes this a discriminator: without it the silence assertion is monotone under
    ///     "the check returns nothing" and would pass against a stub.
    ///   * The declaring file sits in `docs/` and the authority in `scripts/`, with the path
    ///     written repo-relative. Resolving against the declaring file's own directory instead
    ///     of its git root would look for `docs/scripts/suite.json`, find nothing, and fire.
    ///   * The `.git` directory is what makes `tmp` a repo root for that resolution.
    #[test]
    fn cited_prefix_is_silent_when_declared_external_and_its_authority_holds_it() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        std::fs::create_dir_all(tmp.path().join("scripts")).unwrap();
        std::fs::write(
            tmp.path().join("scripts/suite.json"),
            r#"{"cases": [{"id": "TC-01", "query": "q"}]}"#,
        )
        .unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "decl",
            &tmp.path().join("docs/benchmark.md"),
            "---\nexternal_prefix:\n  TC: scripts/suite.json\n---\n\n# Benchmark\n",
        );
        seed_ledger(
            &cat,
            "a",
            &tmp.path().join("docs/a.md"),
            "TC-1 and TC-2 regressed. See CL-1 and CL-2.\n",
        );
        seed_ledger(
            &cat,
            "b",
            &tmp.path().join("docs/b.md"),
            "TC-3 held. CL-3 too.\n",
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_cited_prefix_with_no_definer(&mut ds, &cat.conn).unwrap();
        assert!(
            !v.iter().any(|x| x.detail.contains("`TC-N`")),
            "TC is declared external and scripts/suite.json holds TC-01, so it is owned — not \
             abandoned: {v:?}"
        );
        assert!(
            v.iter().any(|x| x.detail.contains("`CL-N`")),
            "CL declares nothing and must still be reported — the control that keeps the \
             silence above from passing against a check that reports nothing: {v:?}"
        );
    }

    /// A declaration is a claim about a FILE, and a claim that has stopped being true must not
    /// keep muting the check. Here the named authority does not exist — the suite was deleted
    /// or renamed — so the finding fires, and names the stale declaration rather than repeating
    /// the generic remedies, which would send the reader back to the two that damage this state.
    ///
    /// Owned by the EXISTS bound alone: the contains-the-prefix bound cannot run on a file that
    /// is not there. The sibling below is the case that bound owns.
    #[test]
    fn cited_prefix_declared_external_fires_when_the_authority_is_missing() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "decl",
            &tmp.path().join("docs/benchmark.md"),
            "---\nexternal_prefix: {TC: scripts/gone.json}\n---\n\n# Benchmark\n",
        );
        seed_ledger(&cat, "a", &tmp.path().join("docs/a.md"), "TC-1 and TC-2.\n");
        seed_ledger(&cat, "b", &tmp.path().join("docs/b.md"), "TC-3.\n");

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_cited_prefix_with_no_definer(&mut ds, &cat.conn).unwrap();
        assert_eq!(v.len(), 1, "{v:?}");
        let d = &v[0].detail;
        assert!(
            d.contains("external_prefix") && d.contains("scripts/gone.json"),
            "must name the declaration and the authority it points at: {d}"
        );
        assert!(
            d.contains("does not exist"),
            "must say WHY the declaration no longer holds: {d}"
        );
    }

    /// The authority exists but no longer holds a single `TC-<n>` id — the suite was rewritten
    /// under another scheme. Existence alone would earn silence here, so this is the case the
    /// CONTAINS bound owns: the EXISTS bound admits this input, which is what makes the case
    /// reach the bound it is named for.
    #[test]
    fn cited_prefix_declared_external_fires_when_the_authority_no_longer_holds_the_prefix() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        std::fs::create_dir_all(tmp.path().join("scripts")).unwrap();
        // Load-bearing: `TC` appears, but never as `TC-<digits>` — a bare substring test for
        // the prefix would accept this file, and only the id-shaped test refuses it.
        std::fs::write(
            tmp.path().join("scripts/suite.json"),
            r#"{"suite": "TC", "cases": [{"id": "case-01"}]}"#,
        )
        .unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "decl",
            &tmp.path().join("docs/benchmark.md"),
            "---\nexternal_prefix:\n  TC: scripts/suite.json\n---\n\n# Benchmark\n",
        );
        seed_ledger(&cat, "a", &tmp.path().join("docs/a.md"), "TC-1 and TC-2.\n");
        seed_ledger(&cat, "b", &tmp.path().join("docs/b.md"), "TC-3.\n");

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_cited_prefix_with_no_definer(&mut ds, &cat.conn).unwrap();
        assert_eq!(v.len(), 1, "{v:?}");
        let d = &v[0].detail;
        assert!(
            d.contains("external_prefix") && d.contains("scripts/suite.json"),
            "must name the declaration and the authority it points at: {d}"
        );
        assert!(
            d.contains("no `TC-<n>` id"),
            "must say WHY the declaration no longer holds: {d}"
        );
    }

    /// Two declarations of one prefix, one stale and one that holds: silent. Ownership is
    /// established by ANY declaration whose authority still carries the ids — a second artifact
    /// repeating an older path must not un-mute a namespace a correct declaration covers.
    ///
    /// Load-bearing: BOTH declarations are needed. Every sibling fixture has exactly one, where
    /// "any holds" and "all hold" are the same predicate — this is the only case that tells them
    /// apart, and mutating `any` to `all` survived the suite before it was written.
    #[test]
    fn cited_prefix_declared_external_is_silent_when_any_one_declaration_holds() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        std::fs::create_dir_all(tmp.path().join("scripts")).unwrap();
        std::fs::write(tmp.path().join("scripts/suite.json"), r#"{"id": "TC-01"}"#).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "stale",
            &tmp.path().join("docs/old.md"),
            "---\nexternal_prefix: {TC: scripts/gone.json}\n---\n\n# Old\n",
        );
        seed_ledger(
            &cat,
            "live",
            &tmp.path().join("docs/new.md"),
            "---\nexternal_prefix: {TC: scripts/suite.json}\n---\n\n# New\n",
        );
        seed_ledger(&cat, "a", &tmp.path().join("docs/a.md"), "TC-1 and TC-2.\n");
        seed_ledger(&cat, "b", &tmp.path().join("docs/b.md"), "TC-3.\n");

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_cited_prefix_with_no_definer(&mut ds, &cat.conn).unwrap();
        assert!(
            !v.iter().any(|x| x.detail.contains("`TC-N`")),
            "one live declaration is enough; the stale one must not re-arm the finding: {v:?}"
        );
    }

    // ---- scan_entry_prefix_declared_twice --------------------------------------------------

    /// Two artifacts owning one prefix are reported, ONE finding per declarer, each naming
    /// the other — so whichever file a reader opens tells them where the rival is.
    ///
    /// Load-bearing fixture details, each killing a different wrong implementation:
    ///   * `UQ` is declared once: it must stay silent, or the check reports every ledger.
    ///   * `F`/`W` are declared by two session logs: the one shared family, silent.
    ///   * The benchmark claims `TC` through `external_prefix` and a ledger through
    ///     `entry_prefix`: a cross-KIND collision, which a scan reading only one key misses.
    ///   * `d.md` claims `DUP` through BOTH keys, alone: one artifact is one owner, so it is
    ///     not a collision. A scan that counted declarations instead of declarers would
    ///     report a file against itself.
    ///   * `nested/` is its OWN repository (its own `.git`) and also claims `QX`. Ownership is
    ///     per repository, so it collides with nothing; a scan that grouped every repo into
    ///     one would pull it into a/b's collision.
    ///   * Each finding must NOT name its own file among the rivals — "also claimed by
    ///     yourself" sends the reader to the one file that is not the problem.
    #[test]
    fn entry_prefix_declared_twice_reports_each_owner_and_spares_the_shared_family() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        std::fs::create_dir_all(tmp.path().join("nested/.git")).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        for (id, rel, text) in [
            ("a", "docs/a.md", "---\nentry_prefix: QX\n---\n"),
            ("b", "docs/b.md", "---\nentry_prefix: [QX, UQ]\n---\n"),
            (
                "s1",
                "docs/one-session-log.md",
                "---\nentry_prefix: [F, W]\n---\n",
            ),
            (
                "s2",
                "docs/two-session-log.md",
                "---\nentry_prefix: [F, W]\n---\n",
            ),
            (
                "bench",
                "docs/bench.md",
                "---\nexternal_prefix: {TC: scripts/x.json}\n---\n",
            ),
            ("tcl", "docs/tc-ledger.md", "---\nentry_prefix: TC\n---\n"),
            (
                "d",
                "docs/d.md",
                "---\nentry_prefix: DUP\nexternal_prefix: {DUP: scripts/d.json}\n---\n",
            ),
            ("c", "nested/docs/c.md", "---\nentry_prefix: QX\n---\n"),
        ] {
            seed_ledger(&cat, id, &tmp.path().join(rel), text);
        }

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_entry_prefix_declared_twice(&mut ds, &cat.conn).unwrap();
        let by = |id: &str| -> Vec<&Violation> {
            v.iter()
                .filter(|x| x.artifact_id.as_deref() == Some(id))
                .collect()
        };

        assert!(
            by("a").len() == 1 && by("a")[0].detail.contains("b.md"),
            "a's finding must name its rival: {v:?}"
        );
        assert!(
            by("b").len() == 1 && by("b")[0].detail.contains("a.md"),
            "and b's must name a — one finding per declarer: {v:?}"
        );
        assert!(
            !v.iter().any(|x| x.detail.contains("`UQ`")),
            "a prefix declared once is not a collision: {v:?}"
        );
        assert!(
            by("s1").is_empty() && by("s2").is_empty(),
            "F/W are the shared session-log family: {v:?}"
        );
        assert!(
            by("bench").len() == 1 && by("tcl").len() == 1,
            "external_prefix and entry_prefix collide with each other: {v:?}"
        );
        assert!(
            by("d").is_empty(),
            "one artifact claiming a prefix through both keys is one owner: {v:?}"
        );
        assert!(
            by("c").is_empty() && !by("a")[0].detail.contains("nested"),
            "a nested repository's QX is its own namespace: {v:?}"
        );
        assert!(
            !by("a")[0].detail.contains("docs/a.md") && !by("b")[0].detail.contains("docs/b.md"),
            "a finding must not list its own file among the rivals: {v:?}"
        );
        assert!(v.iter().all(|x| x.check == "entry_prefix_declared_twice"));
    }

    /// The scoping guard, pinned in BOTH directions in one test: an unowned prefix cited
    /// inside the active project is reported, and one cited only under a sibling root is
    /// COUNTED as scoped out rather than silently dropped. Two separate prefixes, so a
    /// regression that scopes nothing and one that scopes everything fail differently.
    ///
    /// Regression for
    /// docs/issues/archive/2026-08-27-doctor-still-reports-52pct-foreign-rows-via-six-other-checks.md:
    /// this check was 33 of its own 47 findings foreign, the largest single contributor to a
    /// `doctor` report that was 52% other repos' rows.
    #[test]
    fn cited_prefix_reports_only_the_active_projects_citers() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        let cat = Catalog::open_in_memory().unwrap();

        seed_ledger(
            &cat,
            "in-a",
            &active_root.join("a.md"),
            "ZZ-1 and ZZ-2 here.\n",
        );
        seed_ledger(&cat, "in-b", &active_root.join("b.md"), "ZZ-3 as well.\n");
        seed_ledger(
            &cat,
            "out-c",
            &sibling_root.join("c.md"),
            "QQ-1 and QQ-2 over here.\n",
        );
        seed_ledger(&cat, "out-d", &sibling_root.join("d.md"), "QQ-3 too.\n");

        let ctx = ctx_rooted_at(cat, &active_root);
        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let v = {
            let cat = ctx.catalog.lock();
            scan_cited_prefix_with_no_definer(&mut ds, &cat.conn).unwrap()
        };
        let scoped_out = ds
            .scoped_out()
            .get("cited_prefix_with_no_definer")
            .cloned()
            .unwrap_or_default();

        assert_eq!(
            v.len(),
            1,
            "only the prefix cited under the ACTIVE project may be reported: {v:#?}"
        );
        assert!(
            // `QQ-N` in BACKTICKS, not a bare `QQ`. The detail embeds the absolute paths of
            // the citing files (`Citing files: {}` below), and those live under a
            // `tempfile::tempdir()` whose name carries ~6 random alphanumerics — so a bare
            // substring search can match the fixture's own scratch path instead of a finding.
            // Observed in CI 2026-08-31 (run 33404896131, server-stack lane): this test failed
            // on a detail whose prefix claim was correctly `ZZ-N`, and passed in the runs
            // either side. Flaky at roughly 1-in-800, i.e. often enough to red a branch and
            // rarely enough to look like something else. A backticked token cannot occur in a
            // path, so the assertion now depends only on what the check reports.
            v[0].detail.contains("`ZZ-N`") && !v[0].detail.contains("`QQ-N`"),
            "the reported finding must be ZZ, the in-project one: {}",
            v[0].detail
        );
        assert_eq!(
            scoped_out.values().sum::<usize>(),
            1,
            "QQ must be COUNTED as scoped out, not silently dropped: {scoped_out:?}"
        );
        let key = scoped_out.keys().next().unwrap();
        assert!(
            key.contains("sibling-project"),
            "the drop is attributed to the project that actually cites it: {key}"
        );
    }

    /// The half that must NOT scope, and the reason the fix is not simply "filter by root".
    ///
    /// A prefix defined only in a SIBLING repo is still defined. Narrowing `known_prefixes`
    /// to the active project would make every such prefix — and every cross-repo
    /// `<repo>:<TOKEN>` citation, which the resolver deliberately declines to turn into an
    /// edge — fire as "no definer anywhere in the corpus", manufacturing false positives out
    /// of correct prose.
    ///
    /// The citations here clear both thresholds (3 across 2 files), so a regression fails
    /// loudly rather than passing for the unrelated reason of sitting under the noise floor.
    #[test]
    fn cited_prefix_definers_stay_corpus_wide_across_project_roots() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        let cat = Catalog::open_in_memory().unwrap();

        // The ONLY definer of HY lives outside the active project.
        seed_ledger(
            &cat,
            "sibling-ledger",
            &sibling_root.join("ledger.md"),
            "## HY-1 — the only definer, and it is in another repo\n",
        );
        seed_ledger(
            &cat,
            "in-a",
            &active_root.join("a.md"),
            "HY-1 and HY-2 are referenced here.\n",
        );
        seed_ledger(&cat, "in-b", &active_root.join("b.md"), "So is HY-3.\n");

        let ctx = ctx_rooted_at(cat, &active_root);
        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let v = {
            let cat = ctx.catalog.lock();
            scan_cited_prefix_with_no_definer(&mut ds, &cat.conn).unwrap()
        };
        let scoped_out = ds
            .scoped_out()
            .get("cited_prefix_with_no_definer")
            .cloned()
            .unwrap_or_default();

        assert!(
            v.is_empty(),
            "HY IS defined in the corpus — scoping the definer pass to the active project \
         would turn a legitimate cross-repo citation into a false 'unowned namespace': {v:#?}"
        );
        assert!(
            scoped_out.is_empty(),
            "a known prefix is not a scoped-out finding either — it is simply not a finding: \
         {scoped_out:?}"
        );
    }

    /// A prefix real enough to fire corpus-wide, whose in-project citations fall below the
    /// same thresholds, is scoped out — and keyed by its first citer OUTSIDE the project.
    ///
    /// The paths are chosen so the alphabetically-first citer overall is the IN-project one
    /// (`active-project/` sorts before `sibling-project/`). Keying the drop by `files[0]`,
    /// the obvious shortcut, would file it under the reader's own project root and read as
    /// though their own repo had been excluded from their own report.
    ///
    /// **This fixture has exactly one foreign root by construction** (`sibling_root` alone) —
    /// it credits `n_projects` with the coverage this test actually provides and no more.
    /// It does NOT exercise a prefix whose foreign citers span two or more distinct roots,
    /// which is the case the doc comment's "lower bound" paragraph describes; nothing here
    /// asserts the multi-root count is capped at one, only that the single-root case works.
    #[test]
    fn a_mostly_foreign_prefix_is_scoped_out_and_keyed_outside_the_project() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        let cat = Catalog::open_in_memory().unwrap();

        // One in-project citation: below MIN_CITATIONS and MIN_FILES on its own.
        seed_ledger(
            &cat,
            "in-a",
            &active_root.join("a.md"),
            "A single passing mention of MM-1.\n",
        );
        // Three more elsewhere, which is what carries the prefix over the corpus-wide bar.
        seed_ledger(
            &cat,
            "out-b",
            &sibling_root.join("b.md"),
            "MM-2 and MM-3 are tracked here.\n",
        );
        seed_ledger(&cat, "out-c", &sibling_root.join("c.md"), "As is MM-4.\n");

        let ctx = ctx_rooted_at(cat, &active_root);
        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let v = {
            let cat = ctx.catalog.lock();
            scan_cited_prefix_with_no_definer(&mut ds, &cat.conn).unwrap()
        };
        let scoped_out = ds
            .scoped_out()
            .get(Check::CitedPrefixWithNoDefiner.as_str())
            .cloned()
            .unwrap_or_default();

        assert!(
            v.is_empty(),
            "one in-project citation is below the same floor that keeps UTF-8/SHA-256 quiet: \
         {v:#?}"
        );
        assert_eq!(
            scoped_out.values().sum::<usize>(),
            1,
            "the prefix IS unowned corpus-wide — the metric must still count it: {scoped_out:?}"
        );
        let key = scoped_out.keys().next().unwrap();
        assert!(
            key.contains("sibling-project") && !key.contains("active-project"),
            "keyed by the first citer OUTSIDE the project, not by files[0] — which here is \
         the in-project file: {key}"
        );
    }

    /// `call()`-level guard for Important 3 (2026-09-09 review): `cited_prefix_scoped_by_project`
    /// is read via a bare string literal at its publish site and had ZERO assertions anywhere
    /// in `src/` or `tests/` before this test — a typo or rename on either the write side
    /// (`scan_cited_prefix_with_no_definer`'s `admit` call) or the read side (`call()`'s fold)
    /// would silently drop the whole key, and every existing consumer gates on `is_empty()`,
    /// so the failure mode is a missing key, not an error. `admit`'s own `debug_assert` covers
    /// only the write side and only in debug builds, and cannot see a write/read mismatch
    /// between two independently-typed literals. This drives the same shape as
    /// `a_mostly_foreign_prefix_is_scoped_out_and_keyed_outside_the_project` through `call()`
    /// end-to-end instead of calling the scan function directly, so it exercises the actual
    /// fold-and-publish path a real MCP caller sees.
    #[tokio::test]
    async fn call_publishes_cited_prefix_scoped_by_project_for_a_scoped_out_prefix() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling_root).unwrap();
        let cat = Catalog::open_in_memory().unwrap();

        // One in-project citation: below MIN_CITATIONS and MIN_FILES on its own.
        seed_ledger(
            &cat,
            "in-a",
            &active_root.join("a.md"),
            "A single passing mention of NN-1.\n",
        );
        // Three more elsewhere, which is what carries the prefix over the corpus-wide bar.
        seed_ledger(
            &cat,
            "out-b",
            &sibling_root.join("b.md"),
            "NN-2 and NN-3 are tracked here.\n",
        );
        seed_ledger(&cat, "out-c", &sibling_root.join("c.md"), "As is NN-4.\n");

        let ctx = checkout_ctx(cat, &active_root);
        let out = call(&ctx, json!({})).await.unwrap();

        assert!(
            out["summary"]["by_check"]
                .get("cited_prefix_with_no_definer")
                .is_none_or(|v| v == &json!(0) || v.is_null()),
            "the in-project citation alone must not surface as a finding: {out:#?}"
        );
        let scoped = out["catalog_health"]["cited_prefix_scoped_by_project"]
            .as_object()
            .unwrap_or_else(|| {
                panic!("the scoped-out prefix must be ANNOUNCED, not silently dropped: {out:#?}")
            });
        assert!(!scoped.is_empty(), "{out:#?}");
        let key = scoped.keys().next().unwrap();
        assert!(
            key.contains("sibling-project") && !key.contains("active-project"),
            "keyed by the first citer OUTSIDE the project, same as the direct-scan test: {key}"
        );
    }

    // ---- scan_premature_archive_citation ---------------------------------------------------

    /// Regression for `bug-fix-session-log:F-69` / `claim-decay:DC-2`: a citation written at
    /// fix time naming the path the archive flow *would* create, for a bug that then stayed
    /// open. Nothing else reports it — `audit_doc_refs` caps a source comment to Med by
    /// design, and the guide's archive sweep is triggered BY a move that never happened.
    #[test]
    fn premature_archive_citation_fires_when_the_bug_is_still_live() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_artifact(&cat, "bug", "/repo/docs/issues/2026-08-26-still-open.md");
        seed_ledger(
            &cat,
            "citer",
            &tmp.path().join("guide.md"),
            "Root cause in `docs/issues/archive/2026-08-26-still-open.md`.\n",
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_premature_archive_citation(&cat.conn, &mut ds).unwrap();
        assert_eq!(v.len(), 1, "{v:?}");
        assert_eq!(v[0].check, "premature_archive_citation");
        assert!(
            v[0].detail.contains("2026-08-26-still-open.md"),
            "must name the slug so the fix is actionable: {}",
            v[0].detail
        );
    }

    /// The ordinary, correct case: the bug really is archived. Firing here would flag every
    /// well-formed citation in the repo, which is the failure mode that would get the check
    /// switched off rather than fixed.
    #[test]
    fn premature_archive_citation_is_silent_when_the_archive_path_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_artifact(&cat, "bug", "/repo/docs/issues/archive/2026-08-26-done.md");
        seed_ledger(
            &cat,
            "citer",
            &tmp.path().join("guide.md"),
            "Fixed — see `docs/issues/archive/2026-08-26-done.md`.\n",
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_premature_archive_citation(&cat.conn, &mut ds)
                .unwrap()
                .is_empty(),
            "a citation to a path that exists is not this check's business"
        );
    }

    /// Neither path exists: a plain dead link, which `audit_doc_refs` already reports. This
    /// check claims a specific CAUSE — written-before-the-move — and it cannot know that
    /// about a slug the corpus has never held, so it must not guess.
    #[test]
    fn premature_archive_citation_is_silent_when_neither_path_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "citer",
            &tmp.path().join("guide.md"),
            "See `docs/issues/archive/2026-01-01-never-existed.md`.\n",
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_premature_archive_citation(&cat.conn, &mut ds)
                .unwrap()
                .is_empty(),
            "a dead link with no live twin is audit_doc_refs' finding, not a premature citation"
        );
    }

    /// A retired document citing a path that was correct when written is a record, not drift.
    /// Same exemption `apply_drops`' `archive_drop` makes, for the same reason: rewriting it
    /// would falsify the record to satisfy a linter.
    #[test]
    fn premature_archive_citation_is_silent_for_a_citer_under_archive() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_artifact(&cat, "bug", "/repo/docs/issues/2026-08-26-still-open.md");
        seed_ledger(
            &cat,
            "retired",
            &tmp.path().join("archive").join("old-log.md"),
            "Back then: `docs/issues/archive/2026-08-26-still-open.md`.\n",
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_premature_archive_citation(&cat.conn, &mut ds)
                .unwrap()
                .is_empty(),
            "an archived citer is a historical snapshot and is exempt"
        );
    }

    /// Below `docs/boxes/` there is no archive folder: `archive` there names a box or a
    /// collection, so a live entry of a collection named `archive` still cites, and an entry is
    /// retired by its `archived:` line, where it lies.
    #[test]
    fn premature_archive_citation_reads_a_box_entry_by_its_archived_line_not_its_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_artifact(&cat, "bug", "/repo/docs/issues/2026-08-26-still-open.md");
        let entry = tmp
            .path()
            .join("docs/boxes/runtime/archive/2026-11-24-live.md");
        seed_ledger(
            &cat,
            "live",
            &entry,
            "---\ntitle: live\n---\nSee `docs/issues/archive/2026-08-26-still-open.md`.\n",
        );
        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_premature_archive_citation(&cat.conn, &mut ds).unwrap();
        assert_eq!(
            v.len(),
            1,
            "a live entry of a collection named `archive` is no retired citer: {v:?}"
        );

        std::fs::write(
            &entry,
            "---\ntitle: live\narchived: 2026-11-24\n---\nSee `docs/issues/archive/2026-08-26-still-open.md`.\n",
        )
        .unwrap();
        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_premature_archive_citation(&cat.conn, &mut ds)
                .unwrap()
                .is_empty(),
            "an entry with an `archived:` line is a retired citer"
        );
    }

    /// The archived test of the validity checks: a status, an `archive/` folder outside
    /// `docs/boxes/`, or an `archived:` line. A box or a collection named `archive` is no archive
    /// folder.
    #[test]
    fn row_is_archived_reads_a_box_entry_by_its_archived_line_not_its_folder() {
        let live = "---\ntitle: x\n---\nbody\n";
        let archived = "---\ntitle: x\narchived: 2026-11-24\n---\nbody\n";
        assert!(!row_is_archived(
            "/r/docs/boxes/runtime/archive/2026-11-24-x.md",
            "open",
            live
        ));
        assert!(!row_is_archived(
            "/r/docs/boxes/archive/notes/2026-11-24-x.md",
            "open",
            live
        ));
        assert!(row_is_archived(
            "/r/docs/boxes/runtime/archive/2026-11-24-x.md",
            "open",
            archived
        ));
        assert!(row_is_archived("/r/docs/issues/archive/x.md", "open", live));
        assert!(row_is_archived(
            "/r/docs/trackers/archive/x.md",
            "active",
            live
        ));
        assert!(row_is_archived(
            "/r/docs/boxes/b/c/x.md",
            "superseded",
            live
        ));
        assert!(!row_is_archived("/r/docs/boxes/b/c/x.md", "open", live));
    }

    /// The extractor must not read documentation ABOUT the convention as a citation. Both
    /// shapes occur in `tracker-conventions.md` itself, which is also a catalogued artifact —
    /// so a naive scan would make the guide that teaches the rule the check's loudest
    /// violator.
    #[test]
    fn cited_archive_basenames_ignores_placeholders_and_globs() {
        let names = cited_archive_basenames(
            "write docs/issues/archive/<slug>.md, leave docs/issues/archive/** alone, \
             and cite docs/issues/archive/real-one.md\n",
        );
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(names.contains("real-one.md"), "{names:?}");
    }

    /// `ROW_GRAIN_SCOPED_CHECKS` is the single source of truth for the fold loop AND the
    /// hint legend (2026-09-09 review, Important 2 / Minor 7) — this test guards against it
    /// silently falling behind a new `scope.admit("<check>", ...)` call site. It scans this
    /// file's own source for every LITERAL check-name argument to `scope.admit(`, adds by
    /// hand the six call sites that admit dynamically — all six live in
    /// `scan_artifact_paths` and share the identical `scope.admit(&v.check, id, abs_path)`
    /// shape, so a single `contains` check below guards the shape for all of them at once —
    /// excludes the checks that fold into a DIFFERENT destination map on purpose
    /// (`abs_path_outside_managed_roots` → `outside_scope_refused_by_project`; the four
    /// entry-validity checks → `entry_validity_scoped_by_project`; `cited_prefix_with_
    /// no_definer` is admitted only via `Check::CitedPrefixWithNoDefiner.as_str()`, never a
    /// literal, so the regex below never sees it and it needs no exemption), and asserts
    /// what remains is exactly `ROW_GRAIN_SCOPED_CHECKS`'s own check set.
    ///
    /// **Limitation (2026-09-09 review round 2, Also/Minor):** this test checks set
    /// MEMBERSHIP over literal source text, not per-site correctness, and has two blind
    /// spots as a result. First, it cannot catch a COORDINATED two-site name swap — if
    /// two admit call sites traded their literal check-name strings with each other, the
    /// set of distinct names extracted from the source is unchanged and this test stays
    /// green (this sentence has to describe that shape without writing the call
    /// literally, or the regex below would count the example itself as a real site —
    /// the same no-escape-for-mention trap CLAUDE.md's "Parsers Over a Namespace"
    /// section names). Second, for the six DYNAMIC sites
    /// (`scan_artifact_paths`'s `scope.admit(&v.check, ...)`) it hardcodes every name each
    /// site can possibly produce unconditionally — it confirms the call sites' shape, never
    /// which branch the underlying `check_*` function actually took, so swapping two
    /// `Violation::new(...)` sites within one `check_*` function (there is only one such
    /// function today, `check_frontmatter_id_matches_catalog`, with its two possible
    /// outcomes) would leave this test green too. Neither gap is closed here;
    /// `row_checks_scoped_by_project_table_driven`'s per-check rows are what close them, by
    /// seeding a fixture that forces one specific branch and asserting the scoped-out drop
    /// lands under that check's own name. `every_declared_check_is_scope_gated_or_a_named_
    /// exemption` below is a THIRD, complementary guard — it does not scan call sites at
    /// all, so it cannot tell whether a literal matches an admit() site; what it catches
    /// instead is a brand-new `Check` variant landing in `declare_checks!` with no admit()
    /// call site anywhere and no named exemption, which this source-scanning test cannot
    /// see (it only ever asks "does the scraped set equal `ROW_GRAIN_SCOPED_CHECKS`", so a
    /// check absent from BOTH is invisible to it by construction). Keep both: this one
    /// still catches a literal call-site name drifting out of step with the array (a
    /// failure mode `Check::ALL` set membership cannot see either).
    #[test]
    fn row_checks_scoped_by_project_covers_every_admitting_check() {
        let src = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/librarian/tools/doctor.rs"
        ))
        .expect("src/librarian/tools/doctor.rs must be readable");

        // Scan only the production half of the file. Scanning the whole file (including
        // this test module) is self-defeating for a `.matches().count()` search: this very
        // test's own source line embeds the literal being searched for (to name it in the
        // assertion message below), so counting against `src` in full over-counts by
        // exactly one self-match — measured 2026-09-10, left=7 right=6 the first time this
        // was written as a whole-file count.
        let test_mod_start = src
            .find("#[cfg(test)]")
            .expect("doctor.rs must have a #[cfg(test)] test module");
        let production_src = &src[..test_mod_start];

        // `admit_doc` is the same gate for a scan 25-44 row about a document (E4d Task 3b): it
        // calls `admit` for a catalog row and `admit_rel` for a derived one, under its literal.
        let literal_re = regex::Regex::new(r#"scope\.admit(?:_doc)?\(\s*"([a-z_]+)""#).unwrap();
        let mut admitting: std::collections::BTreeSet<String> = literal_re
            .captures_iter(production_src)
            .map(|c| c[1].to_string())
            .collect();

        // The seven dynamic call sites in `scan_artifact_paths` — each `check_*` function
        // wraps its `Option<Violation>` in this identical shape, so counting occurrences
        // (rather than a bare `contains`) catches a site being added or removed without a
        // matching update to the hand-inserted names below.
        let dynamic_site_count = production_src
            .matches("if scope.admit(&v.check, id, abs_path) {")
            .count();
        assert_eq!(
            dynamic_site_count, 7,
            "scan_artifact_paths is expected to have exactly seven `scope.admit(&v.check, ...)` \
             call sites (abs_path_must_be_absolute, backslash_in_abs_path, ads_colon_in_abs_path, \
             dotdot_segment_in_abs_path, missing_file, row_behind_file, and \
             check_frontmatter_id_matches_catalog's shared site) — a site was added or removed \
             without updating this test's hand-added names below, or this guard stops covering them"
        );
        // check_frontmatter_id_matches_catalog is the one dynamic site with TWO possible
        // outcomes; the other five each produce exactly one fixed check name.
        admitting.insert("frontmatter_id_mismatch".to_string());
        admitting.insert("frontmatter_id_is_not_a_catalog_id".to_string());
        admitting.insert("abs_path_must_be_absolute".to_string());
        admitting.insert("backslash_in_abs_path".to_string());
        admitting.insert("ads_colon_in_abs_path".to_string());
        admitting.insert("dotdot_segment_in_abs_path".to_string());
        admitting.insert("missing_file".to_string());
        admitting.insert("row_behind_file".to_string());

        // Each entry names the map it actually scopes into instead — one comment per
        // entry, so this list stays self-auditing (2026-09-09 review round 2, deferred
        // minor) rather than requiring a reader to cross-reference the doc comment above.
        let exempt: std::collections::BTreeSet<&str> = [
            // -> catalog_health.outside_scope_refused_by_project (dedicated map, not
            // ROW_GRAIN_SCOPED_CHECKS's fold loop — see that map's own fold-site comment).
            "abs_path_outside_managed_roots",
            // -> catalog_health.entry_validity_scoped_by_project (one of the four
            // entry-validity checks folded there, not into the row-grain map).
            "entry_conditional_past_due",
            // -> catalog_health.entry_validity_scoped_by_project.
            "entry_dated_stale",
            // -> catalog_health.entry_validity_scoped_by_project.
            "entry_cited_from_outside_but_undeclared",
            // -> catalog_health.entry_validity_scoped_by_project — the fourth of the
            // four entry-validity checks (see call_wires_in_validity_unparseable_and_
            // scopes_it_like_its_siblings for its own dedicated coverage).
            "validity_unparseable",
        ]
        .into_iter()
        .collect();
        admitting.retain(|c| !exempt.contains(c.as_str()));

        let expected: std::collections::BTreeSet<String> = ROW_GRAIN_SCOPED_CHECKS
            .iter()
            .map(|c| c.as_str().to_string())
            .collect();

        assert_eq!(
            admitting, expected,
            "a scope.admit(...) call site's check name is not covered by \
             ROW_GRAIN_SCOPED_CHECKS (or the const names a check with no admit() call site \
             left) — both the fold loop and the hint legend silently drop whatever this diff \
             shows"
        );
    }
    /// The `Check::ALL`-keyed exhaustiveness guard C3 (2026-09-09 whole-branch review round
    /// 2) asked for, complementary to `row_checks_scoped_by_project_covers_every_admitting_
    /// check` above rather than a replacement for it — that test scans call-site TEXT and
    /// can tell a literal name has drifted out of step with `ROW_GRAIN_SCOPED_CHECKS`; this
    /// one scans `Check::ALL` itself and can tell a brand-new variant was added to
    /// `declare_checks!` with no scoping story at all — no admit() call site, no dedicated
    /// fold, no named exemption. Neither can see what the other sees: the source-scanning
    /// test has no notion of "every declared variant", and this one has no notion of
    /// "a literal string argument". A variant landing in neither guard's picture is exactly
    /// the shape C3 found: five checks pushed unconditionally, invisible to the old test
    /// because they used the dynamic `&v.check` call form, and invisible to a
    /// `Check::ALL`-shaped guard until one existed to ask the question.
    ///
    /// Every one of `Check::ALL`'s variants must fall into EXACTLY one of five buckets:
    /// `ROW_GRAIN_SCOPED_CHECKS` (the general row-grain fold); `AbsPathOutsideManagedRoots`
    /// (its own dedicated `outside_scope_refused_by_project` fold); the four entry-validity
    /// checks (`entry_validity_scoped_by_project`); `CitedPrefixWithNoDefiner` (its own
    /// dedicated `cited_prefix_scoped` fold, admitted only via `.as_str()`, never a
    /// literal); or a named, commented `EXEMPT` entry. `EXEMPT` holds exactly four
    /// variants today, each with a structural reason it needs no per-row scope gate of its
    /// own (the fourth, `UnregisteredWorktreeDir`, is commented where it is listed):
    /// - `SidecarUnparseable` shares its sibling `SidecarShapeDrift`'s check name at BOTH of
    ///   `scan_sidecar_shape_drift`'s two `admit()` call sites — one guarding the
    ///   unparseable-sidecar push, one guarding the shape-drift push, each on the same
    ///   `(id, abs_path)` for its own row — because the function always calls `admit()`
    ///   under the literal name `"sidecar_shape_drift"`, never `"sidecar_unparseable"`. A
    ///   separate fold would double-count gates that already share a name.
    /// - `DeclaredRootMissing` — `scan_declared_project_roots` only ever reads
    ///   `ctx.current_project`'s own `.codescout/workspace.toml`, and both `Violation::new`
    ///   call sites there pass `id: None`, `abs_path` set to `config_display` — the active
    ///   project's own `workspace.toml` path, RepoPath-displayed — never the declared root
    ///   being complained about (which need not exist on disk, that being the finding) and
    ///   never a catalogued artifact's `abs_path` — so this check can structurally never
    ///   surface a foreign-repo row: there is no other repo's `workspace.toml` for it to
    ///   have read in the first place. Stronger than "some path that need not exist": the
    ///   `abs_path` on every finding here is a path this check itself just opened and read.
    ///
    /// - `DuplicateKey` / `InvalidKey` (E4d Task 2) — `read_key_violations` reads only the
    ///   session's own checkout's derived `problem` table and emits rows that name a document of
    ///   that checkout by `rel_path`; it calls no `admit()`, because nothing in that table
    ///   belongs to another project. They are also absent from `by_check` on a repository that
    ///   has not opted in (`Check::is_derived_path_only`).
    ///
    /// Both no-overlap (via the plain `+` length sum below, checked before the sets are
    /// unioned) and no-leftover (`accounted == all`) are asserted, so a variant double-
    /// counted across two buckets is caught exactly like one counted in zero.
    #[test]
    fn every_declared_check_is_scope_gated_or_a_named_exemption() {
        let row_grain: std::collections::BTreeSet<&str> =
            ROW_GRAIN_SCOPED_CHECKS.iter().map(|c| c.as_str()).collect();
        assert_eq!(
            row_grain.len(),
            ROW_GRAIN_SCOPED_CHECKS.len(),
            "ROW_GRAIN_SCOPED_CHECKS contains a duplicate entry — the array is supposed to be \
             a set, and a duplicate would silently double the fold loop's tally for whichever \
             check repeats"
        );

        let outside_managed_roots: std::collections::BTreeSet<&str> =
            [Check::AbsPathOutsideManagedRoots.as_str()]
                .into_iter()
                .collect();

        let entry_validity: std::collections::BTreeSet<&str> = [
            Check::EntryConditionalPastDue.as_str(),
            Check::EntryDatedStale.as_str(),
            Check::EntryCitedFromOutsideButUndeclared.as_str(),
            Check::ValidityUnparseable.as_str(),
        ]
        .into_iter()
        .collect();

        let cited_prefix: std::collections::BTreeSet<&str> =
            [Check::CitedPrefixWithNoDefiner.as_str()]
                .into_iter()
                .collect();

        // EXEMPT — see the doc comment above for why each of these two needs no per-row
        // scope gate of its own. Adding a third exemption here without a matching comment
        // explaining the structural reason defeats the whole point of this test: it exists
        // to force that explanation, not to make the assertion pass.
        let exempt: std::collections::BTreeSet<&str> = [
            // Shares scan_sidecar_shape_drift's check name at both admit() call sites with
            // SidecarShapeDrift — the function calls admit() under "sidecar_shape_drift" at
            // both pushes, never under "sidecar_unparseable".
            Check::SidecarUnparseable.as_str(),
            // scan_declared_project_roots reads only ctx.current_project's own
            // workspace.toml and emits id: None — structurally never a foreign-repo row.
            Check::DeclaredRootMissing.as_str(),
            // scan_retired_objects reads schema_version and sqlite_master and emits
            // id: None with the path PRAGMA database_list reports for this very
            // connection — a machine-local database that belongs to no project and sits
            // under no managed root. There is no artifact, repo or git_root in the finding
            // for a scope gate to test, so a per-row fold would have nothing to fold on.
            // Stronger than "no id": the subject is the catalog this run is already
            // reading, so it can never be another repo's.
            Check::RetiredObjectStillPresent.as_str(),
            // scan_unregistered_worktree_dirs reads only the ACTIVE project's own
            // `<main>/.worktrees/` against `<main>/.git/worktrees/` and emits id: None with the
            // directory it just listed — never a catalogued artifact's abs_path, so there is no
            // foreign-repo row for a scope gate to refuse. Same structural reason as
            // DeclaredRootMissing: there is no other project's tree for it to have read.
            Check::UnregisteredWorktreeDir.as_str(),
            // The two key checks (E4d Task 2) read the SESSION'S OWN checkout's derived `problem`
            // table (`read_key_violations`) and never a catalog row, so they call no `admit()`:
            // the table holds the problems of one checkout, which is the project this report is
            // about, and no other project's row can reach them. Their rows name a document of
            // that checkout by `rel_path`. A wider scope's member checkouts are each read for
            // their own table (a later task), which selects the checkout by scope and does not
            // filter a row.
            Check::DuplicateKey.as_str(),
            Check::InvalidKey.as_str(),
        ]
        .into_iter()
        .collect();

        let bucket_lens = row_grain.len()
            + outside_managed_roots.len()
            + entry_validity.len()
            + cited_prefix.len()
            + exempt.len();

        let mut accounted: std::collections::BTreeSet<&str> = row_grain;
        accounted.extend(&outside_managed_roots);
        accounted.extend(&entry_validity);
        accounted.extend(&cited_prefix);
        accounted.extend(&exempt);

        assert_eq!(
            accounted.len(),
            bucket_lens,
            "two of the five buckets above name the same check — that check is being \
             classified twice, which hides a check that names NEITHER bucket just as \
             effectively as a leftover would"
        );

        let all: std::collections::BTreeSet<&str> = Check::ALL.iter().map(|c| c.as_str()).collect();

        assert_eq!(
            accounted, all,
            "a Check::ALL variant is not accounted for by any of: ROW_GRAIN_SCOPED_CHECKS, \
             AbsPathOutsideManagedRoots's dedicated fold, the four entry-validity checks, \
             CitedPrefixWithNoDefiner's dedicated fold, or a named EXEMPT entry above — a \
             newly declared check with no scoping story at all is invisible to every other \
             guard in this file until this one names it"
        );
    }

    /// Guards `Check::admits_relevance_exemption`'s allow-list against silent drift
    /// when a new `Check` variant is declared (2026-09-09 review round 1, Minor 8).
    /// The predicate is deliberately an explicit, enumerated `matches!` rather than
    /// `Check::ALL` minus some exclusions — the whole point is that a brand-new
    /// variant does NOT opt in by omission. But that means nothing forces a
    /// developer to make the deliberate choice either, unless something reds when
    /// they skip it. This test is that something: `Check::ALL.len()` (via
    /// `declare_checks!`, which the enum, `as_str` and `from_wire` all derive from
    /// the same macro arms) minus the allow-list's own count must equal exactly 2 —
    /// today's two exclusions, named explicitly so the failure message points at
    /// the right variant rather than an arithmetic mismatch. Adding `Check::Foo`
    /// without touching `admits_relevance_exemption` changes `Check::ALL.len()` and
    /// not the allow-list's count, so the two sides of the equality below stop
    /// agreeing — the developer must then look at `Foo` and decide, on purpose,
    /// whether it belongs in the `matches!` arms or joins the named exclusions.
    ///
    /// 2026-09-09 whole-branch review round 2, C1: relevance surfacing and mutation authority
    /// are different questions — see `admits_relevance_exemption`'s own doc comment.
    ///
    /// 2026-09-16: 2 to 3 with `Check::RetiredObjectStillPresent`, which is the case this
    /// test was written for — the count changed, nothing else did, and the choice had to be
    /// made on purpose. It is excluded because the question does not APPLY rather than
    /// because it was weighed and declined: the check emits `id: None` against a
    /// machine-local database, so there is no artifact for relevance to be a property of.
    /// A third kind of exclusion, worth distinguishing from the other two.
    ///
    /// 2026-10-05: 3 to 4 with `Check::UnregisteredWorktreeDir`, excluded for the same reason as
    /// `RetiredObjectStillPresent` — it emits `id: None` for a directory it listed itself, so
    /// there is no artifact for relevance to be a property of.
    ///
    /// E4d Task 2: 6 to 8 with `Check::DuplicateKey` and `Check::InvalidKey`, excluded because
    /// they call no `admit()` at all: they read the derived `problem` table of the session's own
    /// checkout and name a document by `rel_path`, so the relevance exemption has no call site
    /// to apply to.
    #[test]
    fn admits_relevance_exemption_allow_list_stays_exhaustive_over_check_all() {
        let allow_listed = Check::ALL
            .iter()
            .filter(|c| c.admits_relevance_exemption())
            .count();
        assert!(
            !Check::CitedPrefixWithNoDefiner.admits_relevance_exemption(),
            "CitedPrefixWithNoDefiner must stay excluded — its id is a namespace \
             prefix, not an artifact id"
        );
        assert!(
            !Check::RetiredObjectStillPresent.admits_relevance_exemption(),
            "RetiredObjectStillPresent must stay excluded — it emits id: None against a \
             machine-local database, so there is no artifact for relevance to be a property \
             OF. Excluded because the question does not apply, not because it was judged \
             and declined"
        );
        assert!(
            !Check::UnregisteredWorktreeDir.admits_relevance_exemption(),
            "UnregisteredWorktreeDir must stay excluded — it emits id: None for a directory it \
             listed itself, so there is no artifact for relevance to be a property OF"
        );
        assert!(
            !Check::DuplicateKey.admits_relevance_exemption()
                && !Check::InvalidKey.admits_relevance_exemption(),
            "the key checks must stay excluded — they read the derived `problem` table of the \
             session's own checkout, call no admit(), and name a document by rel_path, so there \
             is no catalogued artifact id for relevance to be a property OF"
        );
        assert_eq!(
            Check::ALL.len() - allow_listed,
            5,
            "Check::ALL grew or shrank without a matching, deliberate update to \
             admits_relevance_exemption's matches! arms — a new check defaults to \
             EXCLUDED (the safe polarity), but that exclusion must be a choice this \
             test forces, not an accident it stays silent about"
        );
    }

    /// Table-driven per-site coverage for the row-grain checks (2026-09-09 review, Important
    /// 4a/4b), replacing the eight remaining mutation tests the original Task 4 report proposed
    /// and never wrote. Each row seeds ONE scoped-out finding — a fixture under `sibling_dir`
    /// (`git_root/packages/theirs`), a sibling of the fixture's `abs_path`
    /// (`git_root/packages/mine`) that is under `git_root` but NOT under `abs_path`, the same
    /// discrimination `params_behind_body_scopes_by_abs_path_not_by_git_root` uses — then runs
    /// the owning `scan_*` function at `Scope::Project` and asserts BOTH halves of Ruling 17:
    /// the row is silent (`v.is_empty()`) AND its drop is announced under its own wire name
    /// (`DoctorScope::scoped_out()`), never merely dropped. That second half had no coverage at
    /// all before this test for nine of `ROW_GRAIN_SCOPED_CHECKS`'s twelve members — including
    /// `params_behind_body`, whose only prior scope test asserts silence but never inspects
    /// `scoped_out()`.
    ///
    /// **Twelve rows for twelve checks (2026-09-09 review round 2, Open 2)** — a function that
    /// emits two checks (`scan_undefined_entries`, `scan_augmentation_declared_but_absent`,
    /// `scan_artifact_paths`) now gets TWO rows, one per check, rather than one row standing in
    /// for both. The round-1 version left three checks (`entry_without_definition`,
    /// `augmentation_declaration_unparseable`, `frontmatter_id_is_not_a_catalog_id`) uncovered
    /// here on the theory that `row_checks_scoped_by_project_covers_every_admitting_check`
    /// above substituted for them — the reviewer read how that guard works and found the
    /// substitution does not hold: it is a source-text membership scan, so a *coordinated*
    /// two-site name swap leaves its set unchanged, and its one dynamic site
    /// (`frontmatter_id_mismatch` / `frontmatter_id_is_not_a_catalog_id`, both from
    /// `check_frontmatter_id_matches_catalog`) has both names hardcoded unconditionally —
    /// the guard confirms the call site's *shape* and then asserts coverage without ever
    /// reading which branch that function actually took. The three rows added here are the
    /// only coverage in this file that exercises `check_frontmatter_id_matches_catalog`'s own
    /// branch selection and each of the other two sites' real gate, rather than a regex over
    /// the source that names them.
    #[test]
    fn row_checks_scoped_by_project_table_driven() {
        // Named aliases rather than the bare `Box<dyn Fn(...)>` spelled out on the struct
        // fields — clippy::type_complexity flags the inline form, and the alias is also just
        // more readable at each of the twelve call sites below.
        type RowSetup = Box<dyn Fn(&Catalog, &std::path::Path)>;
        // Runs the owning scan_* function; wraps `scan_artifact_paths`'s extra
        // `roots`/`known_elsewhere` params (both `&[]` in its rows below — irrelevant to
        // either frontmatter-id check, neither of which gates on them) and its `(violations,
        // scoped)` tuple return down to the shared `Vec<Violation>` shape.
        type RowRun =
            Box<dyn Fn(&mut scope::DoctorScope, &rusqlite::Connection) -> Result<Vec<Violation>>>;

        struct Row {
            name: &'static str,
            expected_check: &'static str,
            /// Seeds a single scoped-out finding under `dir`.
            setup: RowSetup,
            run: RowRun,
        }

        let rows: Vec<Row> = vec![
            Row {
                name: "scan_frontmatter_status_mismatches",
                expected_check: "frontmatter_status_mismatch",
                setup: Box::new(|cat, dir| {
                    let path = dir.join("status-mismatch.md");
                    std::fs::write(&path, "---\nstatus: open\n---\nbody\n").unwrap();
                    let abs = crate::util::fs::RepoPath::from(path.as_path()).into_string();
                    // Direct INSERT rather than `seed_artifact`: that helper pins
                    // `status: 'active'`, and this row needs a catalog status that DIFFERS
                    // from the file's frontmatter `status: open` to trigger the mismatch.
                    cat.conn
                        .execute(
                            "INSERT INTO artifact \
                             (id, abs_path, kind, status, created_at, updated_at, file_mtime, \
                              file_sha256) \
                             VALUES ('status-mismatch', ?1, 'spec', 'superseded', 0, 0, 0, '')",
                            rusqlite::params![abs],
                        )
                        .unwrap();
                }),
                run: Box::new(scan_frontmatter_status_mismatches),
            },
            Row {
                name: "scan_entry_defined_twice",
                expected_check: "entry_defined_twice",
                setup: Box::new(|cat, dir| {
                    let path = dir.join("dup.md");
                    // `entry_prefix: [BL]` is required by `declared_entry_prefixes` — without
                    // it the file's own duplicate headings below are invisible to this scan.
                    std::fs::write(
                        &path,
                        "---\nentry_prefix: [BL]\n---\n# L\n\n## BL-1 — first\n\ntext\n\n\
                         ## BL-1 — second\n",
                    )
                    .unwrap();
                    let abs = crate::util::fs::RepoPath::from(path.as_path()).into_string();
                    seed_artifact(cat, "dup", &abs);
                }),
                run: Box::new(scan_entry_defined_twice),
            },
            Row {
                name: "scan_entry_prefix_declared_twice",
                expected_check: "entry_prefix_declared_twice",
                setup: Box::new(|cat, dir| {
                    // Two ledgers in one directory both claiming `QQ` — the smallest real
                    // collision. Both land under the sibling dir, so both must be scoped out.
                    for name in ["qq-one", "qq-two"] {
                        let path = dir.join(format!("{name}.md"));
                        std::fs::write(&path, "---\nentry_prefix: QQ\n---\n# L\n").unwrap();
                        let abs = crate::util::fs::RepoPath::from(path.as_path()).into_string();
                        seed_artifact(cat, name, &abs);
                    }
                }),
                run: Box::new(scan_entry_prefix_declared_twice),
            },
            Row {
                name: "scan_terminal_status_with_caveat",
                expected_check: "terminal_status_with_caveat",
                setup: Box::new(|cat, dir| {
                    seed_bug(cat, dir, "capname", "fixed", Some("needs re-verification"));
                }),
                run: Box::new(scan_terminal_status_with_caveat),
            },
            Row {
                name: "scan_augmentation_declared_but_absent",
                expected_check: "augmentation_declared_but_absent",
                setup: Box::new(|cat, dir| {
                    seed_declared(cat, dir, "declname", Some("true"), false);
                }),
                run: Box::new(scan_augmentation_declared_but_absent),
            },
            Row {
                name:
                    "scan_augmentation_declared_but_absent (augmentation_declaration_unparseable)",
                expected_check: "augmentation_declaration_unparseable",
                setup: Box::new(|cat, dir| {
                    // "maybe" is none of true/yes/on/1, false/no/off/0, nor a `.yaml`/`.yml`
                    // path — `parse_declaration` returns `Unparseable`, the sibling finding
                    // this same scan emits from its OTHER admit() site. Added 2026-09-09
                    // review round 2 (Open 2): the round-1 table left this check's own
                    // admit() site unexercised, relying on a source-text membership scan
                    // instead.
                    seed_declared(cat, dir, "unparseabledecl", Some("maybe"), false);
                }),
                run: Box::new(scan_augmentation_declared_but_absent),
            },
            Row {
                name: "scan_artifact_paths (frontmatter_id_mismatch)",
                expected_check: "frontmatter_id_mismatch",
                setup: Box::new(|cat, dir| {
                    // A well-formed 16-hex id that is simply not THIS row's id — clears
                    // `is_librarian_id` so it routes to `frontmatter_id_mismatch`, not
                    // `frontmatter_id_is_not_a_catalog_id`.
                    let path = dir.join("idmismatch.md");
                    std::fs::write(&path, "---\nid: 0123456789abcdef\n---\nbody\n").unwrap();
                    let abs = crate::util::fs::RepoPath::from(path.as_path()).into_string();
                    seed_artifact(cat, "idmismatch", &abs);
                }),
                run: Box::new(|scope, conn| {
                    let (v, _scoped) = scan_artifact_paths(conn, &[], &[], scope)?;
                    Ok(v)
                }),
            },
            Row {
                name: "scan_artifact_paths (frontmatter_id_is_not_a_catalog_id)",
                expected_check: "frontmatter_id_is_not_a_catalog_id",
                setup: Box::new(|cat, dir| {
                    // "template-placeholder" is not 16-hex — `is_librarian_id` fails, so
                    // `check_frontmatter_id_matches_catalog` takes its OTHER branch and
                    // names `frontmatter_id_is_not_a_catalog_id` instead of
                    // `frontmatter_id_mismatch`. This is the only coverage in this file of
                    // that branch selection: `row_checks_scoped_by_project_covers_every_
                    // admitting_check` hardcodes both names for this dynamic site
                    // unconditionally and so cannot tell them apart (2026-09-09 review
                    // round 2, Open 2).
                    let path = dir.join("notcatalogid.md");
                    std::fs::write(&path, "---\nid: template-placeholder\n---\nbody\n").unwrap();
                    let abs = crate::util::fs::RepoPath::from(path.as_path()).into_string();
                    seed_artifact(cat, "notcatalogid", &abs);
                }),
                run: Box::new(|scope, conn| {
                    let (v, _scoped) = scan_artifact_paths(conn, &[], &[], scope)?;
                    Ok(v)
                }),
            },
        ];

        for row in rows {
            let tmp = tempfile::tempdir().unwrap();
            let git_root = tmp.path().join("repo");
            // load-bearing: abs_path must be a CHILD of git_root, exactly as in
            // `params_behind_body_scopes_by_abs_path_not_by_git_root` — Project scope
            // (matches on abs_path) and Repo scope (matches on git_root) must actually
            // disagree for a sibling-directory fixture to prove anything.
            let abs_path = git_root.join("packages/mine");
            std::fs::create_dir_all(&abs_path).unwrap();
            let sibling_dir = git_root.join("packages/theirs");
            std::fs::create_dir_all(&sibling_dir).unwrap();

            let cat = Catalog::open_in_memory().unwrap();
            (row.setup)(&cat, &sibling_dir);

            let cp = std::sync::Arc::new(crate::librarian::current_project::CurrentProject {
                abs_path: abs_path.clone(),
                git_root: git_root.clone(),
                main_root: None,
                umbrella: None,
            });
            let ctx = TestToolContextBuilder::new(cat)
                .with_current_project(cp)
                .build();
            // Task 7 (review round 1, Commit B): the catalog is locked once, here,
            // before `ds` is built, and the connection is passed straight in.
            let cat = ctx.catalog.lock();
            let mut ds =
                scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn)
                    .unwrap();
            let v = (row.run)(&mut ds, &cat.conn).unwrap();
            assert!(
                v.is_empty(),
                "{}: a sibling package's finding under git_root but outside abs_path must be \
                 scoped OUT at Project scope, not reported: {v:?}",
                row.name
            );
            assert_eq!(
                ds.scoped_out()
                    .keys()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                vec![row.expected_check],
                "{}: the scoped-out drop must be ANNOUNCED under its own wire name via \
                 DoctorScope::scoped_out() — silence here means row_checks_scoped_by_project \
                 would undercount with nobody able to tell (2026-09-09 review, Important 4a/4b)",
                row.name
            );
        }
    }

    #[tokio::test]
    async fn doctor_call_surfaces_seeded_drift() {
        let cat = Catalog::open_in_memory().unwrap();
        // 6 seeded artifact rows + 1 commit row. Each fault triggers ALL
        // applicable checks (e.g. a backslash path also fails `missing_file`
        // because no host file lives at the bogus path) — so we assert
        // by per-check counts, not by total.
        seed_artifact(&cat, "bad-backslash", "C:/users\\marius\\foo.md");
        seed_artifact(&cat, "bad-ads", "C:/users/foo.txt:stream");
        seed_artifact(&cat, "bad-dotdot", "/home/marius/../etc/passwd");
        seed_artifact(&cat, "bad-missing", "/definitely/not/a/real/path.md");
        // Wrong-shape row — relative string stored where abs is required.
        // Found in the wild during the post-#69 live-catalog smoke test.
        seed_artifact(&cat, "bad-relative", "docs/issues/foo.md");
        // Clean path: absolute, exists, forward-slash form, no backslash / ADS
        // colon / `..` — so it trips none of the checks (notably not missing_file).
        // Must exist on the host running the suite, so it is platform-specific:
        // `/tmp` on unix, `C:/Windows` on Windows (the drive colon is not an ADS
        // colon — same reason the `C:/` seeds above fire only their other checks).
        #[cfg(unix)]
        let clean_path = "/tmp";
        #[cfg(windows)]
        let clean_path = "C:/Windows";
        seed_artifact(&cat, "clean", clean_path);
        seed_commit(&cat, "abc123", "C:/users\\marius");

        // No managed roots: the outside-roots check is skipped entirely, so
        // this existing assertion set is unchanged by its addition.
        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let (v, _) = scan_artifact_paths(&cat.conn, &[], &[], &mut ds).unwrap();
        let mut by_check: std::collections::BTreeMap<&str, usize> = Default::default();
        for x in &v {
            *by_check.entry(x.check.as_str()).or_insert(0) += 1;
        }
        assert_eq!(by_check.get("backslash_in_abs_path").copied(), Some(1));
        assert_eq!(by_check.get("ads_colon_in_abs_path").copied(), Some(1));
        assert_eq!(by_check.get("dotdot_segment_in_abs_path").copied(), Some(1));
        assert_eq!(by_check.get("abs_path_must_be_absolute").copied(), Some(1));
        // 5 missing-file hits: bad-backslash, bad-ads, bad-dotdot, bad-missing,
        // and bad-relative (Path::exists on "docs/issues/foo.md" resolves
        // against the test runner's cwd and finds nothing). clean_path exists, so
        // it does not fire.
        assert_eq!(by_check.get("missing_file").copied(), Some(5));

        let r = scan_commits_git_root(&cat.conn, &mut ds).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].check, "backslash_in_git_root");
    }

    #[tokio::test]
    async fn doctor_reports_catalog_health_hidden_rows() {
        let cat = Catalog::open_in_memory().unwrap();
        seed_artifact(&cat, "hidden", "/nonexistent/hidden/path.md");
        cat.conn
            .execute(
                "UPDATE artifact SET missing_since = 1 WHERE id = 'hidden'",
                [],
            )
            .unwrap();
        #[cfg(unix)]
        let live_path = "/tmp";
        #[cfg(windows)]
        let live_path = "C:/Windows";
        seed_artifact(&cat, "live", live_path);

        let tmp = tempfile::tempdir().unwrap();
        let ctx = checkout_ctx(cat, tmp.path());
        let out = call(&ctx, json!({})).await.unwrap();
        assert!(out["catalog_health"]["hidden_rows"].as_u64().unwrap() >= 1);
        assert_eq!(
            out["catalog_health"]["move_candidates"].as_u64().unwrap(),
            0
        );
    }

    #[tokio::test]
    async fn doctor_surfaces_move_candidate_via_commit_hash_overlap() {
        // The active project IS a real git repo: detect_move_candidates
        // opens it via git2 to walk its own reachable commit set (see
        // gc.rs's MECHANISM NOTE on detect_move_candidates for why a pure
        // commits-table query can't answer this — `hash` is that table's
        // PRIMARY KEY, so a naive self-join can never find an overlap).
        let dir = tempfile::tempdir().unwrap();
        let new_root_path = dir.path().join("newrepo");
        std::fs::create_dir_all(&new_root_path).unwrap();
        let repo = git2::Repository::init(&new_root_path).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Test").unwrap();
        config.set_str("user.email", "test@test.com").unwrap();
        std::fs::write(new_root_path.join("a.txt"), "hello").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(std::path::Path::new("a.txt")).unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig = repo.signature().unwrap();
        let h1 = repo
            .commit(Some("HEAD"), &sig, &sig, "init", &tree, &[])
            .unwrap()
            .to_string();
        let new_root = crate::util::fs::RepoPath::from_path(&new_root_path).into_string();

        let cat = Catalog::open_in_memory().unwrap();
        // same hash, attributed to a now-dead root — the move signal.
        seed_commit(&cat, &h1, "/gone/oldrepo");
        let current_project =
            std::sync::Arc::new(crate::librarian::current_project::CurrentProject {
                abs_path: new_root_path.clone(),
                git_root: new_root_path.clone(),
                main_root: None,
                umbrella: None,
            });
        opt_in_in_place(&new_root_path);
        let ctx = TestToolContextBuilder::new(cat)
            .with_current_project(current_project)
            .build();

        let out = call(&ctx, json!({})).await.unwrap();
        assert!(out["catalog_health"]["move_candidates"].as_u64().unwrap() >= 1);
        let detail = out["catalog_health"]["move_candidates_detail"]
            .as_array()
            .unwrap();
        assert_eq!(detail[0]["old_root"], "/gone/oldrepo");
        assert_eq!(detail[0]["new_root"], new_root);
    }

    #[tokio::test]
    // Runs on a checkout that keeps its rows on purpose: a run that stops them omits the
    // row-upkeep keys, so the absence asserts below would be vacuous there.
    async fn doctor_reports_no_overlay_check() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let ctx = checkout_ctx(cat, tmp.path());
        let out = call(&ctx, json!({})).await.unwrap();
        let by_check = out["summary"]["by_check"].as_object().unwrap();
        assert!(
            !by_check.contains_key("worktree_scoped_row"),
            "{by_check:?}"
        );
        assert!(
            !by_check.contains_key("active_worktree_registration_root_missing"),
            "{by_check:?}"
        );
        assert!(
            by_check.contains_key("unregistered_worktree_dir"),
            "{by_check:?}"
        );
    }

    /// Builds a real `<tmp>/main` + linked-worktree-under-main layout on disk
    /// (a `.git` FILE at the worktree root pointing `gitdir:` back at the
    /// main repo's `.git/worktrees/<name>`), matching exactly what
    /// `is_linked_worktree` / `worktree_main_root` read. Returns
    /// `(tmp, main_root, worktree_root)`; `tmp` must stay alive for the
    /// duration of the test (dropping it deletes the directory).
    fn make_worktree_fixture() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let tmp = tempfile::TempDir::new().unwrap();
        let main_root = tmp.path().join("main");
        std::fs::create_dir_all(main_root.join(".git")).unwrap();
        let worktree_root = main_root.join(".worktrees/feat");
        std::fs::create_dir_all(&worktree_root).unwrap();
        std::fs::write(
            worktree_root.join(".git"),
            format!(
                "gitdir: {}/main/.git/worktrees/feat\n",
                tmp.path().display()
            ),
        )
        .unwrap();
        (tmp, main_root, worktree_root)
    }

    /// Ruling 17 for the row-grain checks: a finding on a row outside the active project is
    /// scoped OUT of the report and the drop is announced. `frontmatter_id_mismatch` stands for
    /// the row-grain checks: its sibling-root row is dropped, the in-project one kept, and both
    /// the row-grain and the outside-roots tallies name the sibling root.
    ///
    /// Regression for
    /// docs/issues/archive/2026-08-27-doctor-still-reports-52pct-foreign-rows-via-six-other-checks.md.
    #[tokio::test]
    async fn frontmatter_id_mismatch_scopes_out_a_sibling_projects_row() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        let cat = Catalog::open_in_memory().unwrap();

        // A stale frontmatter id (declared 16-hex, differs from the catalog row) is the
        // cheapest of the four scoped checks to seed, and the one whose repair is
        // root-scoped — so it is the check the scoping is supposed to bring into line.
        let stale = "---\nid: aaaaaaaaaaaaaaaa\nkind: bug\n---\n\n# x\n";
        seed_ledger(
            &cat,
            "bbbbbbbbbbbbbbbb",
            &active_root.join("docs/in.md"),
            stale,
        );
        // Outside the active project, so scoped out.
        seed_ledger(
            &cat,
            "cccccccccccccccc",
            &sibling_root.join("docs/out.md"),
            stale,
        );

        let ctx = checkout_ctx(cat, &active_root);
        let out = call(&ctx, json!({})).await.unwrap();

        assert_eq!(
            out["summary"]["by_check"]["frontmatter_id_mismatch"],
            json!(1),
            "the sibling-root row must be scoped out and the in-project one kept: {out:#?}"
        );
        let kept: Vec<&serde_json::Value> = out["violations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["check"] == "frontmatter_id_mismatch")
            .collect();
        assert!(
            kept[0]["path"].as_str().unwrap().contains("active-project"),
            "the survivor is the ACTIVE project's row, not whichever sorted first: {:#?}",
            kept[0]
        );

        // `frontmatter_id_mismatch`'s scoped-out sibling-root row lands in
        // `row_checks_scoped_by_project`.
        // `abs_path_outside_managed_roots` is a DIFFERENT check that also fires for
        // the sibling row (it is not inside `active_root`'s managed roots), but
        // `DoctorScope::admit`'s refusal for that check folds into
        // `outside_roots_by_project` instead — asserted separately below.
        let scoped = &out["catalog_health"]["row_checks_scoped_by_project"];
        let scoped_obj = scoped
            .as_object()
            .expect("the drop must be announced, not silent");
        let sibling_count: u64 = scoped_obj
            .iter()
            .filter(|(k, _)| k.contains("sibling-project"))
            .map(|(_, v)| v.as_u64().unwrap())
            .sum();
        assert_eq!(
            sibling_count, 1,
            "sibling-project contributes only frontmatter_id_mismatch here — \
     abs_path_outside_managed_roots now lands in outside_roots_by_project: {scoped:#?}"
        );
        let total: u64 = scoped_obj.values().map(|n| n.as_u64().unwrap()).sum();
        assert_eq!(
            total, 1,
            "sibling-project's frontmatter_id_mismatch is the only row-grain drop in this map: {scoped:#?}"
        );

        // `abs_path_outside_managed_roots`'s own scope-refused row: the sibling
        // row is outside `active_root`'s managed roots (this ctx has no `main_root`
        // linking it to it), and not `known_elsewhere` — so it folds into
        // `outside_roots_by_project`.
        let outside = out["catalog_health"]["outside_roots_by_project"]
            .as_object()
            .expect("the drop must be announced, not silent");
        let outside_sibling: u64 = outside
            .iter()
            .filter(|(k, _)| k.contains("sibling-project"))
            .map(|(_, v)| v.as_u64().unwrap())
            .sum();
        assert_eq!(
            outside_sibling, 1,
            "sibling-project's row is outside managed roots too — a second, independent \
     check dropping the same row: {outside:#?}"
        );
    }

    /// The emitted hint must name every check it scoped out.
    ///
    /// Reds on drift that was already live: the hand-written prose at the hint site
    /// listed six of the seven scoped checks, so `frontmatter_status_mismatch` findings
    /// were dropped from every report while the sentence explaining the drop never
    /// named them — a reader who saw the count and went looking had six names to search
    /// for and no way to learn a seventh existed.
    ///
    /// **Asserts on `catalog_health.hint` from a real report, never on
    /// `scoped_row_check_names()`.** Written the second way first, it passed instantly
    /// against the live drift: a generator compared to itself is a tautology, and the
    /// only thing that makes this test evidence is that the string under assertion is
    /// the one a caller actually reads.
    #[tokio::test]
    async fn the_scoped_row_check_hint_names_every_check_it_scoped() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        let cat = Catalog::open_in_memory().unwrap();
        // Any one foreign row of any scoped check arms the hint; the assertion below is
        // about the SENTENCE, not about which check happened to fire.
        let stale = "---\nid: aaaaaaaaaaaaaaaa\nkind: bug\n---\n\n# x\n";
        seed_ledger(
            &cat,
            "cccccccccccccccc",
            &sibling_root.join("docs/out.md"),
            stale,
        );

        let ctx = checkout_ctx(cat, &active_root);
        let out = call(&ctx, json!({})).await.unwrap();
        let hint = out["catalog_health"]["hint"].as_str().unwrap_or_default();
        assert!(
            hint.contains("were scoped OUT of this report"),
            "fixture must arm the row-check hint or the loop below asserts over nothing: {hint}"
        );

        for check in ROW_GRAIN_SCOPED_CHECKS {
            assert!(
                hint.contains(check.as_str()),
                "{} is scoped OUT of the report but is not named in the sentence that \
                 explains the drop — the reader is handed a count and cannot learn which \
                 checks it covers: {hint}",
                check.as_str()
            );
        }
    }

    // ---- declared_root_missing ----------------------------------------------------

    fn write_workspace_toml(root: &std::path::Path, body: &str) {
        let dir = root.join(".codescout");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("workspace.toml"), body).unwrap();
    }

    fn declared_ctx(abs_path: std::path::PathBuf, git_root: std::path::PathBuf) -> ToolContext {
        let cp = std::sync::Arc::new(crate::librarian::current_project::CurrentProject {
            abs_path,
            git_root,
            main_root: None,
            umbrella: None,
        });
        opt_in_in_place(&cp.git_root);
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_current_project(cp)
            .build()
    }

    async fn doctor_at(root: std::path::PathBuf) -> Value {
        let ctx = declared_ctx(root.clone(), root);
        call(&ctx, json!({})).await.unwrap()
    }

    fn violations_named<'a>(out: &'a Value, check: &str) -> Vec<&'a Value> {
        out["violations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["check"] == check)
            .collect()
    }
    /// Two declarations that resolve and one that does not.
    ///
    /// The two good entries are not decoration: a check that fired on every declaration
    /// would pass a test that only planted a bad one, and `root = "."` is the entry every
    /// real config carries.
    #[tokio::test]
    async fn declared_root_missing_fires_only_on_the_root_that_is_not_a_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        std::fs::create_dir_all(root.join("crates").join("real-subproject")).unwrap();
        write_workspace_toml(
            &root,
            r#"
[workspace]
name = "fixture"

[[project]]
id = "root"
root = "."

[[project]]
id = "real"
root = "crates/real-subproject"

[[project]]
id = "ghost"
root = "work/elsewhere/ghost"
"#,
        );

        let out = doctor_at(root).await;
        let fired = violations_named(&out, "declared_root_missing");
        assert_eq!(
            fired.len(),
            1,
            "only the missing root may fire; `.` and an existing subdir must not: {fired:#?}"
        );
        let detail = fired[0]["detail"].as_str().unwrap();
        assert!(detail.contains("\"ghost\""), "names the id: {detail}");
        assert!(
            detail.contains("work/elsewhere/ghost"),
            "names the declared root: {detail}"
        );
        let health = &out["catalog_health"]["declared_roots"];
        assert_eq!(
            health["declared"], 3,
            "counts every declaration, not just the failures"
        );
        assert_eq!(health["missing"], 1);
        assert!(
            out["catalog_health"]["hint"]
                .as_str()
                .unwrap()
                .contains("declared_root_missing"),
            "the hint must surface it — a finding nobody is pointed at is not a report"
        );
    }

    /// The `Path::join` trap. Joining an ABSOLUTE declared root onto the base DISCARDS the
    /// base, so an absolute declaration would be validated against itself and pass. The
    /// decoy here is a directory that really exists outside the workspace — the exact
    /// shape of the bug this check was written for, where sibling repos stood declared as
    /// sub-projects — so the only thing that can make this fail is the `is_absolute`
    /// branch actually running.
    #[tokio::test]
    async fn declared_root_missing_fires_on_an_absolute_root_even_though_it_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let sibling = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        assert!(sibling.path().is_dir(), "the decoy must really exist");
        let elsewhere = sibling.path().to_str().unwrap().replace('\\', "/");
        write_workspace_toml(
            &root,
            &format!(
                "[workspace]\nname = \"fixture\"\n\n\
                 [[project]]\nid = \"sibling-repo\"\nroot = \"{elsewhere}\"\n"
            ),
        );

        let out = doctor_at(root).await;
        let fired = violations_named(&out, "declared_root_missing");
        assert_eq!(
            fired.len(),
            1,
            "an absolute root must never pass by being joined onto itself: {fired:#?}"
        );
        let detail = fired[0]["detail"].as_str().unwrap();
        assert!(detail.contains("ABSOLUTE"), "says what is wrong: {detail}");
        assert!(
            detail.contains("[[umbrella]]"),
            "names where a sibling repo belongs: {detail}"
        );
    }

    /// A declared root that resolves to a FILE. The spec is "exists and is a directory",
    /// and only the second half is load-bearing here — a `root` pointing at a file routes
    /// every per-project write under a path that can never hold a directory.
    ///
    /// Added because the mutation `is_dir()` -> `exists()` survived the first four tests:
    /// every fixture used a root that was absent entirely, so the distinction the check
    /// claims to make was never once executed. Observed, not reasoned — 5/5 stayed green
    /// under the mutation before this test existed.
    #[tokio::test]
    async fn declared_root_missing_fires_when_the_root_exists_but_is_a_file() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        std::fs::write(root.join("not-a-dir"), "i am a file").unwrap();
        write_workspace_toml(
            &root,
            "[workspace]\nname = \"fixture\"\n\n\
             [[project]]\nid = \"impostor\"\nroot = \"not-a-dir\"\n",
        );

        let out = doctor_at(root).await;
        let fired = violations_named(&out, "declared_root_missing");
        assert_eq!(
            fired.len(),
            1,
            "a file is not a project root, however present it is: {fired:#?}"
        );
        let detail = fired[0]["detail"].as_str().unwrap();
        assert!(
            detail.contains("exists but is not a directory"),
            "distinguishes this from an absent path, since the two need different fixes: \
             {detail}"
        );
    }

    /// A skip must not read as a pass. A linked worktree carries no config of its own —
    /// the file is gitignored and does not travel — so discovery inherits main's and this
    /// check reports nothing. The `note` is the only thing separating that from a clean
    /// bill of health.
    #[tokio::test]
    async fn declared_roots_states_the_worktree_skip_instead_of_reporting_a_pass() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        // Deliberately no .codescout/workspace.toml.
        let cp = std::sync::Arc::new(crate::librarian::current_project::CurrentProject {
            abs_path: root.clone(),
            git_root: root,
            main_root: Some(std::path::PathBuf::from("/main/checkout")),
            umbrella: None,
        });
        opt_in_in_place(&cp.git_root);
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_current_project(cp)
            .build();

        let out = call(&ctx, json!({})).await.unwrap();
        assert!(violations_named(&out, "declared_root_missing").is_empty());
        let health = &out["catalog_health"]["declared_roots"];
        assert!(health["config"].is_null());
        let note = health["note"].as_str().unwrap();
        assert!(note.contains("worktree"), "names the reason: {note}");
        assert!(
            note.contains("NOT checked"),
            "says it did not check, not that it passed: {note}"
        );
    }

    /// The misleading-green case: zero violations, and no reason to believe zero. A config
    /// that cannot be parsed is reported as unchecked rather than left silent.
    #[tokio::test]
    async fn declared_roots_marks_an_unparseable_config_as_unchecked_not_clean() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        write_workspace_toml(&root, "this is not = = toml [[[\n");

        let out = doctor_at(root).await;
        assert!(violations_named(&out, "declared_root_missing").is_empty());
        let note = out["catalog_health"]["declared_roots"]["note"]
            .as_str()
            .unwrap();
        assert!(note.contains("unparseable"), "{note}");
        assert!(note.contains("NOT checked"), "{note}");
        assert!(note.contains("not a pass"), "{note}");
    }

    /// The base and the config come from ONE variable. Here the config lives at the
    /// project root while `git_root` is an ancestor carrying none, and a same-named
    /// `decoy/` directory exists under the git root only — so resolving against the wrong
    /// base would find something and pass.
    ///
    /// That is not hypothetical symmetry: validating a mis-rooted config against the root
    /// it was mis-rooted *from* is precisely how the original defect went unnoticed for a
    /// month.
    #[tokio::test]
    async fn declared_roots_resolve_against_the_directory_owning_the_config() {
        let tmp = tempfile::tempdir().unwrap();
        let git_root = tmp.path().to_path_buf();
        let project = git_root.join("sub").join("project");
        std::fs::create_dir_all(project.join("inner")).unwrap();
        std::fs::create_dir_all(git_root.join("decoy")).unwrap();
        write_workspace_toml(
            &project,
            "[workspace]\nname = \"fixture\"\n\n\
             [[project]]\nid = \"inner\"\nroot = \"inner\"\n\n\
             [[project]]\nid = \"decoy\"\nroot = \"decoy\"\n",
        );

        let ctx = declared_ctx(project, git_root);
        let out = call(&ctx, json!({})).await.unwrap();

        let fired = violations_named(&out, "declared_root_missing");
        assert_eq!(
            fired.len(),
            1,
            "`inner` resolves under the config's own directory; `decoy` exists only under \
             the git root and must fire: {fired:#?}"
        );
        assert!(fired[0]["detail"].as_str().unwrap().contains("\"decoy\""));
        assert!(
            out["catalog_health"]["declared_roots"]["config"]
                .as_str()
                .unwrap()
                .contains("sub/project"),
            "reports the config it actually read, so the base is auditable"
        );
    }

    // ---- unregistered_worktree_dir ----------------------------------------------------

    const GHOST_SESSION: &str = "b80a27d4-9729-40ef-8c28-ad8982df6d13";
    const GHOST_SESSION_2: &str = "bf44ba81-4cb3-4fdc-a92b-0780646ca7b9";

    /// The shape measured 2026-10-05: a directory under `.worktrees/` with no `.git`, holding only
    /// a dead session's gitignored `.buddy/<id>/` residue.
    fn plant_unregistered_dir(root: &std::path::Path, name: &str, with_residue: bool) {
        let dir = root.join(".worktrees").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        if with_residue {
            std::fs::create_dir_all(dir.join(".buddy").join(GHOST_SESSION)).unwrap();
            std::fs::create_dir_all(dir.join(".codescout")).unwrap();
            std::fs::write(
                dir.join(".codescout").join("cc_session_id"),
                format!("{GHOST_SESSION_2}\n"),
            )
            .unwrap();
        }
    }

    /// Exactly the unregistered directories are flagged, and the registered one is not.
    ///
    /// The registered worktree is the control a fire-on-everything check fails; the plain FILE
    /// under `.worktrees/` is the control for a check that flags every entry rather than every
    /// directory; `empty` (no residue) is the control for a check that only fires when it can
    /// name an author, and must say so rather than invent one. Driven through `call`, the real
    /// entry, so the wiring (violations list, `catalog_health`, hint) is under test too.
    #[tokio::test]
    async fn an_unregistered_worktree_dir_is_flagged_and_a_registered_one_is_not() {
        let (_tmp, root) = repo_with_registered_worktree();
        plant_unregistered_dir(&root, "ghost", true);
        plant_unregistered_dir(&root, "empty", false);
        std::fs::write(root.join(".worktrees").join("README"), "not a worktree").unwrap();

        let out = doctor_at(root.clone()).await;
        let fired = violations_named(&out, "unregistered_worktree_dir");
        let mut names: Vec<String> = fired
            .iter()
            .map(|v| {
                std::path::Path::new(v["path"].as_str().unwrap())
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec!["empty", "ghost"],
            "exactly the unregistered directories fire — not the registered worktree, not a \
             plain file: {fired:#?}"
        );

        let ghost = fired
            .iter()
            .find(|v| v["path"].as_str().unwrap().ends_with("/ghost"))
            .unwrap();
        let detail = ghost["detail"].as_str().unwrap();
        assert!(
            detail.contains(GHOST_SESSION) && detail.contains(GHOST_SESSION_2),
            "names the session(s) the residue records, from BOTH sources: {detail}"
        );
        assert!(
            detail.contains("git worktree list") && detail.contains("git status"),
            "says why no other instrument reports it: {detail}"
        );
        let empty = fired
            .iter()
            .find(|v| v["path"].as_str().unwrap().ends_with("/empty"))
            .unwrap();
        assert!(
            empty["detail"]
                .as_str()
                .unwrap()
                .contains("not establishable"),
            "a dir with no residue must say its author is unknown, not invent one: {}",
            empty["detail"]
        );

        let health = &out["catalog_health"]["unregistered_worktree_dirs"];
        assert_eq!(health["scanned"], 3, "{health}");
        assert_eq!(health["registered"], 1, "{health}");
        assert_eq!(health["unregistered"], 2, "{health}");
        assert!(
            out["catalog_health"]["hint"]
                .as_str()
                .unwrap()
                .contains("unregistered_worktree_dir"),
            "the hint must surface it — a finding nobody is pointed at is not a report"
        );
    }

    /// The positive twin: a `.worktrees/` holding ONLY registered worktrees is silent. Without
    /// it, a check that fired on every directory would pass the test above.
    #[tokio::test]
    async fn a_dot_worktrees_holding_only_registered_worktrees_is_silent() {
        let (_tmp, root) = repo_with_registered_worktree();

        let out = doctor_at(root).await;
        assert!(
            violations_named(&out, "unregistered_worktree_dir").is_empty(),
            "a registered worktree must not be flagged: {out:#}"
        );
        let health = &out["catalog_health"]["unregistered_worktree_dirs"];
        assert_eq!(health["scanned"], 1, "the directory WAS examined: {health}");
        assert_eq!(health["unregistered"], 0, "{health}");
    }

    /// A session running IN a linked worktree must scan the MAIN checkout's `.worktrees/`, which
    /// is where its siblings live. Scanning its own root finds nothing and reports clean from the
    /// one place that cannot see the problem — so this runs from inside `registered` and demands
    /// both that `ghost` is found and that the worktree the session stands in is NOT flagged.
    #[tokio::test]
    async fn the_scan_resolves_the_main_checkouts_worktrees_from_inside_a_linked_worktree() {
        let (_tmp, root) = repo_with_registered_worktree();
        plant_unregistered_dir(&root, "ghost", true);
        let own = root.join(".worktrees").join("registered");
        assert!(
            crate::librarian::current_project::is_linked_worktree(&own),
            "the fixture must really be a linked worktree"
        );
        let cp = std::sync::Arc::new(crate::librarian::current_project::CurrentProject {
            abs_path: own.clone(),
            git_root: own.clone(),
            main_root: crate::librarian::current_project::worktree_main_root(&own),
            umbrella: None,
        });
        assert!(cp.main_root.is_some(), "main root must resolve from `.git`");
        opt_in_in_place(&own);
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_current_project(cp)
            .build();

        let out = call(&ctx, json!({})).await.unwrap();
        let fired = violations_named(&out, "unregistered_worktree_dir");
        assert_eq!(
            fired.len(),
            1,
            "only `ghost` — not the worktree this session is standing in: {fired:#?}"
        );
        assert!(fired[0]["path"].as_str().unwrap().ends_with("/ghost"));
    }

    /// A skip must not read as a pass: a project with no `.worktrees/` reports why it checked
    /// nothing, and fires nothing.
    #[tokio::test]
    async fn a_project_with_no_dot_worktrees_states_that_nothing_was_checked() {
        let tmp = tempfile::tempdir().unwrap();
        let out = doctor_at(tmp.path().to_path_buf()).await;
        assert!(violations_named(&out, "unregistered_worktree_dir").is_empty());
        let note = out["catalog_health"]["unregistered_worktree_dirs"]["note"]
            .as_str()
            .unwrap();
        assert!(note.contains(".worktrees"), "{note}");
    }

    // ---- entry_indegree / scan_conditional_past_due ------------------------------------

    /// A minimal entry ledger: write it to disk AND seed its catalog row, since both
    /// checks read the file (for citations/declarations) and the catalog (for the
    /// abs_path to read it from).
    fn seed_ledger(cat: &Catalog, id: &str, path: &std::path::Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        let row = TestArtifactRowBuilder::new(id).with_abs_path(path).build();
        art_upsert(cat, &row).unwrap();
    }

    /// A ctx with no active project, for the entry-validity scan family's tests that
    /// exercise exposure/declaration/archived-row logic and don't care about project
    /// scoping (Fix 2, MF-1). `current_project: None` is exactly the "no scoping —
    /// report everything" case the scans themselves implement, so these tests see the
    /// same unscoped behaviour they pinned before ctx was threaded through. Backed by
    /// its own throwaway in-memory catalog — the scans only read `ctx.current_project`,
    /// never `ctx.catalog`, so it need not be the same catalog as the test's `cat`.
    fn unscoped_ctx() -> ToolContext {
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build()
    }
    /// A throwaway connection for `DoctorScope::new`'s `conn` parameter, paired
    /// with `unscoped_ctx()` (review round 1, Commit B): every call site that
    /// uses this helper constructs `Scope::All`, whose `roots.is_empty()` branch
    /// makes `DoctorScope::new` skip `cross_root_cites` entirely — `conn` is
    /// never queried on that path, so it need not be a connection to the same
    /// catalog `unscoped_ctx()` wraps, or carry any schema at all.
    fn unscoped_conn() -> rusqlite::Connection {
        rusqlite::Connection::open_in_memory().unwrap()
    }

    /// The exposure-map key: `entry_indegree` counts against the file that DEFINES the
    /// entry, so a test faking exposure must name the same definer or the scan looks up a
    /// key that is not there. Taking the path explicitly is the point — `F-1` is defined
    /// in every session log, and a bare token no longer identifies a Statement.
    fn deg_key(path: &std::path::Path, token: impl Into<String>) -> (String, String) {
        // `RepoPath`, not `to_string_lossy`: the scans key this map on the CATALOG's
        // `abs_path`, which is forward-slash by invariant (check #1). `to_string_lossy`
        // yields the NATIVE spelling, so on Windows every lookup missed, exposure read as
        // zero, and 30 of this module's tests asserted 1 and got 0 — green on Linux,
        // red on all three Windows lanes since 2026-08-20.
        (
            crate::util::fs::RepoPath::from_path(path).into_string(),
            token.into(),
        )
    }

    #[test]
    fn indegree_counts_cross_file_citations_and_excludes_the_definer() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a.md");
        let b = tmp.path().join("b.md");
        let c = tmp.path().join("c.md");
        let cat = Catalog::open_in_memory().unwrap();
        // a.md DEFINES R-1 and cites it twice in its own index table and prose — neither
        // may count, because a same-file citation is a SelfCite, not exposure.
        seed_ledger(
            &cat,
            "a",
            &a,
            "## Index\n| R-1 | x |\n\n## R-1 — the law\n\nas R-1 says, ...\n",
        );
        // Two DISTINCT files cite R-1 from outside. `extract()` dedups citations of the
        // same (kind, token) WITHIN one document (see `entry_indegree`'s doc comment), so
        // this is deliberately two files rather than one file citing twice — that would
        // measure something else.
        seed_ledger(&cat, "b", &b, "see R-1\n");
        seed_ledger(&cat, "c", &c, "and again R-1\n");

        let deg = entry_indegree(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            &cat.conn,
        )
        .unwrap();
        assert_eq!(
            deg.get(&deg_key(&a, "R-1")).copied(),
            Some(2),
            "b.md and c.md's citations both count — a.md defines R-1, so its own index \
         row and prose must not inflate its exposure"
        );
    }

    #[test]
    fn conditional_past_due_fires_only_above_the_exposure_gate() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-1 — exposed\n\n**Valid:** conditional — until the plan edit lands\n\n\
     ## R-2 — ignored\n\n**Valid:** conditional — until something else\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-1"), 9usize);
        deg.insert(deg_key(&p, "R-2"), 1usize);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_conditional_past_due(&mut ds, &cat.conn, &deg).unwrap();
        assert_eq!(
            v.len(),
            1,
            "only the exposed conditional is worth anyone's time: {v:#?}"
        );
        assert!(v[0].detail.contains("R-1"));
        assert!(
            v[0].detail.contains("until the plan edit lands"),
            "the worklist must carry the condition to adjudicate, not just an id"
        );
        assert_eq!(v[0].check, "entry_conditional_past_due");
    }

    #[test]
    fn conditional_past_due_fires_exactly_at_the_exposure_threshold() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-3 — at the line\n\n**Valid:** conditional — the boundary case\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-3"), EXPOSURE_THRESHOLD);
        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert_eq!(
            scan_conditional_past_due(&mut ds, &cat.conn, &deg)
                .unwrap()
                .len(),
            1,
            "exposure == EXPOSURE_THRESHOLD must fire — the gate is `<`, not `<=`"
        );

        deg.insert(deg_key(&p, "R-3"), EXPOSURE_THRESHOLD - 1);
        assert!(
            scan_conditional_past_due(&mut ds, &cat.conn, &deg)
                .unwrap()
                .is_empty(),
            "one below the threshold must not fire"
        );
    }
    /// The withheld count shares the reported side's boundary: an entry AT `EXPOSURE_THRESHOLD`
    /// is reported and so is NOT withheld; one below it is withheld and not reported. Pinned for
    /// all three floor-gated scans, one fresh `DoctorScope` per exposure level so a count carried
    /// over from the first pass cannot satisfy the second. Complements
    /// `call_counts_the_candidates_the_exposure_floor_withheld_and_names_its_scope`, which uses
    /// exposures 0 and 5 and so cannot tell `<` from `<=` or a floor off by one.
    #[test]
    fn the_withheld_count_and_the_reported_rows_split_at_the_same_boundary() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-1 — conditional\n\n**Valid:** conditional — the boundary case\n\n\
             ## D-1 — stale\n\n**Valid:** dated 2020-01-01\n\n\
             ## U-1 — undeclared\n\nnothing declared\n",
        );
        let run = |exposure: usize| {
            let mut deg = std::collections::BTreeMap::new();
            for token in ["R-1", "D-1", "U-1"] {
                deg.insert(deg_key(&p, token), exposure);
            }
            let mut ds = scope::DoctorScope::new(
                super::super::scope::Scope::All,
                &unscoped_ctx(),
                &unscoped_conn(),
            )
            .unwrap();
            let reported = scan_conditional_past_due(&mut ds, &cat.conn, &deg)
                .unwrap()
                .len()
                + scan_dated_stale(&mut ds, &cat.conn, &deg, i64::MAX / 2)
                    .unwrap()
                    .len()
                + scan_cited_but_undeclared(&mut ds, &cat.conn, &deg)
                    .unwrap()
                    .len();
            (reported, ds.below_floor_in_scope().clone())
        };

        let (reported, withheld) = run(EXPOSURE_THRESHOLD);
        assert_eq!(reported, 3, "all three fire at exactly the floor");
        assert!(
            withheld.is_empty(),
            "an entry AT the floor is reported, so it must not also be counted as withheld: \
             {withheld:?}"
        );

        let (reported, withheld) = run(EXPOSURE_THRESHOLD - 1);
        assert_eq!(reported, 0, "none fires one below the floor");
        assert_eq!(
            withheld,
            std::collections::BTreeMap::from([
                ("entry_conditional_past_due".to_string(), 1),
                ("entry_dated_stale".to_string(), 1),
                ("entry_cited_from_outside_but_undeclared".to_string(), 1),
            ]),
            "one below the floor each scan withholds exactly its one candidate, under its own \
             check name"
        );
    }

    #[test]
    fn conditional_past_due_does_not_read_a_nested_childs_declaration_as_the_parents() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        // PV-2 (the parent, level 3) declares nothing itself; its nested child PV-8
        // (level 4) sits WHOLLY inside PV-2's section text and declares conditional.
        // Without truncation, PV-2 would read PV-8's declaration as its own under
        // `parse_validity`'s first-wins rule.
        seed_ledger(
            &cat,
            "led",
            &p,
            "### PV-2 — parent, no declaration of its own\n\n\
     prose about the parent\n\n\
     #### PV-8 — nested child\n\n\
     **Valid:** conditional — the child's own event\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "PV-2"), EXPOSURE_THRESHOLD);
        deg.insert(deg_key(&p, "PV-8"), EXPOSURE_THRESHOLD);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_conditional_past_due(&mut ds, &cat.conn, &deg).unwrap();
        assert_eq!(
            v.len(),
            1,
            "PV-2 declares nothing of its own and must not inherit PV-8's declaration: {v:#?}"
        );
        assert!(v[0].detail.contains("PV-8"));
    }

    #[test]
    fn conditional_past_due_swallows_a_malformed_valid_line_rather_than_reporting_it() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-7 — malformed\n\n**Valid:** not-a-real-class\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-7"), EXPOSURE_THRESHOLD);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_conditional_past_due(&mut ds, &cat.conn, &deg)
                .unwrap()
                .is_empty(),
            "a malformed declaration is `validity_unparseable`'s finding, not this check's"
        );
    }

    #[test]
    fn conditional_past_due_treats_a_token_absent_from_indegree_as_zero_exposure() {
        // Same defect class as `scan_dated_stale`'s identical `unwrap_or(0)` line
        // (`entry_indegree` omits uncited/ambiguous tokens rather than inserting a
        // zero for them, so the missing-key branch is the majority case in the live
        // corpus). This adds a test to `scan_conditional_past_due` without touching its
        // logic or any pre-existing test — pinning the defect CLASS, not a one-off.
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-52 — never mentioned in indegree\n\n**Valid:** conditional — until \
         something happens\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-98"), EXPOSURE_THRESHOLD + 50);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_conditional_past_due(&mut ds, &cat.conn, &deg)
                .unwrap()
                .is_empty(),
            "a token with no entry in `indegree` at all must be treated as zero \
         exposure, not skip the gate"
        );
    }

    #[test]
    fn conditional_past_due_skips_an_archived_definer_located_under_archive_path() {
        let tmp = tempfile::tempdir().unwrap();
        let archive_dir = tmp.path().join("archive");
        let p = archive_dir.join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-60 — archived by path\n\n**Valid:** conditional — until X\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-60"), EXPOSURE_THRESHOLD + 3);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_conditional_past_due(&mut ds, &cat.conn, &deg)
                .unwrap()
                .is_empty(),
            "a definer located under an /archive/ path segment must not be reported \
         even though its exposure clears the gate — mirrors entry_indegree's \
         Ruling 15/16 on the citing side"
        );
    }

    #[test]
    fn conditional_past_due_reports_only_the_active_twin_when_a_token_has_an_archived_definer() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let active = tmp.path().join("active.md");
        let archived = tmp.path().join("archived.md");
        seed_ledger(
            &cat,
            "active",
            &active,
            "## R-61 — active twin\n\n**Valid:** conditional — until Y\n",
        );
        std::fs::write(
            &archived,
            "## R-61 — archived twin\n\n**Valid:** conditional — until Y\n",
        )
        .unwrap();
        let row = TestArtifactRowBuilder::new("archived")
            .with_abs_path(&archived)
            .with_status("archived")
            .build();
        art_upsert(&cat, &row).unwrap();

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&active, "R-61"), EXPOSURE_THRESHOLD + 3);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_conditional_past_due(&mut ds, &cat.conn, &deg).unwrap();
        assert_eq!(
            v.len(),
            1,
            "R-61 is defined in both an active and an archived file; only the active \
         one may be reported — the archived twin must not double the finding: {v:#?}"
        );
        assert_eq!(v[0].artifact_id, Some("active".to_string()));
    }

    #[test]
    fn indegree_omits_a_token_with_more_than_one_definer() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let a = tmp.path().join("a.md");
        let b = tmp.path().join("b.md");
        let c = tmp.path().join("c.md");
        // F-1 is defined in BOTH a.md and b.md — two unrelated per-work-stream session
        // logs reusing the same low number, exactly the F-N/W-N collision Ruling 14
        // exists for. c.md cites it from outside either.
        seed_ledger(
            &cat,
            "a",
            &a,
            "## F-1 — stream A's first finding\n\nprose\n",
        );
        seed_ledger(
            &cat,
            "b",
            &b,
            "## F-1 — stream B's first finding\n\nprose\n",
        );
        seed_ledger(&cat, "c", &c, "cites F-1 from a third file\n");

        let deg = entry_indegree(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            &cat.conn,
        )
        .unwrap();
        assert_eq!(
            (deg.get(&deg_key(&a, "F-1")), deg.get(&deg_key(&b, "F-1")),),
            (None, None),
            "a token with 2 definers must contribute NO exposure — its key must be absent \
         entirely, not merely zero: {deg:?}"
        );
    }
    /// The defect the definer-keying exists to remove. Before it, `F-1`'s two definers
    /// made the bare token ambiguous and it contributed NO exposure at all — measured
    /// 2026-08-21, that exempted 252 `F`/`W` Statements carrying 442 entry-grain edges
    /// from all three exposure-gated checks, and all 32 live
    /// `entry_cited_from_outside_but_undeclared` rows named some other prefix. A
    /// stem-qualified citation names ONE definer, so it resolves.
    ///
    /// **The exemption's size and the worklist delta are different numbers, in different
    /// units.** This function counts distinct citing FILES and the gate is 5 of them,
    /// where those 442 are entry-to-entry EDGES — many from one file. Across all 252 F/W
    /// destinations `entry_cite`'s maximum distinct-citer count is 4, so the immediate
    /// effect of this fix on the reported worklist was a single row (`F-9`, at 5 citing
    /// files, which clears only because non-ledger citers — specs, bug files, READMEs —
    /// produce exposure here while producing no `entry_cite` row at all). The mechanism is
    /// what changed; the population it will price grows as qualified citation spreads.
    #[test]
    fn indegree_attributes_a_stem_qualified_citation_to_its_specific_definer() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let a = tmp.path().join("stream-a-log.md");
        let b = tmp.path().join("stream-b-log.md");
        let c = tmp.path().join("citer.md");
        seed_ledger(
            &cat,
            "a",
            &a,
            "## F-1 — stream A's first finding\n\nprose\n",
        );
        seed_ledger(
            &cat,
            "b",
            &b,
            "## F-1 — stream B's first finding\n\nprose\n",
        );
        // Qualified by file STEM — the form the existing ledgers use whenever several of
        // them share a prefix.
        seed_ledger(&cat, "c", &c, "see stream-a-log:F-1 for why\n");

        let deg = entry_indegree(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            &cat.conn,
        )
        .unwrap();
        assert_eq!(
            deg.get(&deg_key(&a, "F-1")).copied(),
            Some(1),
            "the qualifier names stream-a-log, so the exposure is A's: {deg:?}"
        );
        assert_eq!(
            deg.get(&deg_key(&b, "F-1")),
            None,
            "and B must not receive exposure it did not earn — pooling both ledgers under \
             one `F-1` key is the whole defect this keying removes: {deg:?}"
        );
    }

    /// A qualified citation of your OWN file is a SelfCite, decided exactly as
    /// `resolve`'s `[only]` arm decides it. A hand-maintained `## Index` row that spells
    /// its own ledger's stem must not inflate the entry it points at — 28.5% of ledger
    /// citations sit in such rows.
    #[test]
    fn indegree_treats_a_qualified_citation_of_your_own_file_as_a_self_cite() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let own = tmp.path().join("own-log.md");
        seed_ledger(
            &cat,
            "own",
            &own,
            "## Index\n| own-log:F-1 | x |\n\n## F-1 — the finding\n\nprose\n",
        );

        let deg = entry_indegree(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            &cat.conn,
        )
        .unwrap();
        assert_eq!(
            deg.get(&deg_key(&own, "F-1")),
            None,
            "a ledger citing its own entry by its own stem is a SelfCite, not exposure — \
             otherwise an index row arms the gate on its own entry: {deg:?}"
        );
    }

    /// Where this function deliberately DIVERGES from `resolve`, pinned so the
    /// divergence cannot be "simplified" away into parity. `resolve` answers "can this be
    /// an edge" and stops at `CrossRepo`; this one answers "how exposed is this entry",
    /// and `call`'s own comment states that narrowing the metric to the active project
    /// "would understate real cross-repo exposure and manufacture false negatives".
    #[test]
    fn indegree_falls_back_to_the_token_half_when_a_qualifier_does_not_resolve() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let def = tmp.path().join("the-law.md");
        let unrelated = tmp.path().join("unrelated.md");
        let c1 = tmp.path().join("c1.md");
        let c2 = tmp.path().join("c2.md");
        seed_ledger(&cat, "def", &def, "## R-9 — the law\n\nprose\n");
        seed_ledger(&cat, "unrelated", &unrelated, "## Z-1 — other\n\nprose\n");
        // A genuine CROSS-REPO reference: `codescout` names no file in this corpus.
        seed_ledger(&cat, "c1", &c1, "see codescout:R-9 over there\n");
        // A qualifier naming a real local file that does NOT define R-9 — Dangling to
        // `resolve`, still exposure here.
        seed_ledger(&cat, "c2", &c2, "see unrelated:R-9\n");

        let deg = entry_indegree(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            &cat.conn,
        )
        .unwrap();
        assert_eq!(
            deg.get(&deg_key(&def, "R-9")).copied(),
            Some(2),
            "both unresolvable qualifiers fall back to the token half, which has exactly \
             one definer — dropping them would manufacture the false negatives call() \
             forbids: {deg:?}"
        );
    }
    /// A colliding stem is reported, never guessed — the fourth mechanism copied from
    /// `resolve`'s `CrossRepoToken` arm, and the one a `[only]` → `[only, ..]` slip drops
    /// silently. Confirmed by mutation 2026-08-21: relaxing that slice pattern to take the
    /// first candidate left all 156 doctor tests green until this test existed. `W-3`'s
    /// shape again — the copy inherited the sibling's discipline but not its tests,
    /// because those tests are named for `resolve`.
    #[test]
    fn indegree_does_not_guess_when_two_files_share_the_qualifiers_stem() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let dir_a = tmp.path().join("a");
        let dir_b = tmp.path().join("b");
        std::fs::create_dir_all(&dir_a).unwrap();
        std::fs::create_dir_all(&dir_b).unwrap();
        // Same STEM, different directories — `Corpus.by_stem` PUSHES rather than inserts
        // for exactly this case, and so does the map built here.
        let log_a = dir_a.join("log.md");
        let log_b = dir_b.join("log.md");
        let citer = tmp.path().join("citer.md");
        seed_ledger(&cat, "log-a", &log_a, "## F-1 — A's finding\n\nprose\n");
        seed_ledger(&cat, "log-b", &log_b, "## F-1 — B's finding\n\nprose\n");
        seed_ledger(&cat, "citer", &citer, "see log:F-1\n");

        let deg = entry_indegree(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            &cat.conn,
        )
        .unwrap();
        assert_eq!(
            (
                deg.get(&deg_key(&log_a, "F-1")),
                deg.get(&deg_key(&log_b, "F-1")),
            ),
            (None, None),
            "`log` names two files, so the qualifier resolves to neither; the fallback then \
             finds two active definers for the bare token and stays ambiguous. Guessing the \
             first candidate would credit whichever path happens to sort first: {deg:?}"
        );
    }

    #[test]
    fn indegree_excludes_archived_citers_but_still_allows_an_archived_definer() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let a = tmp.path().join("a.md");
        let b = tmp.path().join("b.md");
        let c = tmp.path().join("c.md");

        // The definer itself is archived. Ruling 15 leaves the defining side alone: an
        // archived file still defines its token.
        std::fs::write(&a, "## R-1 — the law\n\nprose\n").unwrap();
        let row_a = TestArtifactRowBuilder::new("a")
            .with_abs_path(&a)
            .with_status("archived")
            .build();
        art_upsert(&cat, &row_a).unwrap();

        // An active citer — must count.
        seed_ledger(&cat, "b", &b, "see R-1\n");

        // An archived citer — must NOT count.
        std::fs::write(&c, "also see R-1\n").unwrap();
        let row_c = TestArtifactRowBuilder::new("c")
            .with_abs_path(&c)
            .with_status("archived")
            .build();
        art_upsert(&cat, &row_c).unwrap();

        let deg = entry_indegree(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            &cat.conn,
        )
        .unwrap();
        assert_eq!(
            deg.get(&deg_key(&a, "R-1")).copied(),
            Some(1),
            "only b.md's active citation may count — a.md is still R-1's definer despite \
         being archived, and c.md's archived citation must not add exposure: {deg:?}"
        );

        // The assertion above is INSENSITIVE to whether a.md is genuinely registered as
        // R-1's definer: with only one archived co-definer, "correctly registered" and
        // "silently dropped from `definer`" both leave R-1 with the same one active
        // definer overall, so a mutation that also strips archived rows from the DEFINING
        // side (not just the citing side) leaves the assertion above green — the exact gap
        // this test's own name was found not to cover. Pin it with a second token that has
        // ONLY archived definers: two archived files defining R-2 gives 0 ACTIVE definers
        // among 2 raw ones, which is genuinely ambiguous (neither wins per Ruling 16), so
        // R-2 must stay ABSENT from the map. If archived rows were ever silently dropped
        // from `definer` entirely, R-2 would read as a 0-raw-definer (merely undefined)
        // token instead — which this filter correctly does NOT treat as ambiguous — and
        // would wrongly let it through.
        let a2 = tmp.path().join("a2.md");
        let a3 = tmp.path().join("a3.md");
        let d = tmp.path().join("d.md");
        for (id, p) in [("a2", &a2), ("a3", &a3)] {
            std::fs::write(p, "## R-2 — also the law\n\nprose\n").unwrap();
            let row = TestArtifactRowBuilder::new(id)
                .with_abs_path(p)
                .with_status("archived")
                .build();
            art_upsert(&cat, &row).unwrap();
        }
        seed_ledger(&cat, "d", &d, "see R-2\n");

        let deg = entry_indegree(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            &cat.conn,
        )
        .unwrap();
        assert_eq!(
            (deg.get(&deg_key(&a2, "R-2")), deg.get(&deg_key(&a3, "R-2")),),
            (None, None),
            "R-2 has two definers and NEITHER is active — genuinely ambiguous per Ruling 16, \
         and must stay dropped even though both would-be definers are archived (not \
         undefined): {deg:?}"
        );
    }

    #[test]
    fn indegree_treats_a_token_as_unique_when_exactly_one_definer_is_active() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let archived_def = tmp.path().join("old.md");
        let active_def = tmp.path().join("new.md");
        let citer = tmp.path().join("citer.md");

        // Two RAW definers for the same token: one archived, one active. Per
        // the tie-break of `entry_indegree_over`, the sole ACTIVE
        // definer wins and the token is
        // NOT ambiguous — an archived co-definer never creates ambiguity. This is
        // mutation MR-5's target: the OLD rule ("ambiguous whenever raw definer count > 1")
        // would drop this token; the current rule must not.
        std::fs::write(&archived_def, "## R-5 — the old law\n\nprose\n").unwrap();
        let row = TestArtifactRowBuilder::new("old")
            .with_abs_path(&archived_def)
            .with_status("archived")
            .build();
        art_upsert(&cat, &row).unwrap();

        seed_ledger(
            &cat,
            "new",
            &active_def,
            "## R-5 — the current law\n\nprose\n",
        );
        seed_ledger(&cat, "citer", &citer, "see R-5\n");

        let deg = entry_indegree(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            &cat.conn,
        )
        .unwrap();
        assert_eq!(
            deg.get(&deg_key(&active_def, "R-5")).copied(),
            Some(1),
            "one archived co-definer must not make an otherwise-unique active definer read \
         as ambiguous: {deg:?}"
        );
    }

    #[test]
    fn indegree_excludes_a_citer_archived_by_location_not_status() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let def = tmp.path().join("led.md");
        let active_citer = tmp.path().join("b.md");
        let archive_dir = tmp.path().join("docs").join("issues").join("archive");
        let located_citer = archive_dir.join("old-bug.md");

        seed_ledger(&cat, "led", &def, "## R-1 — the law\n\nprose\n");
        seed_ledger(&cat, "b", &active_citer, "see R-1\n");

        // This repo archives files by MOVING them under an `archive/` directory while
        // leaving `status:` at the bug's OUTCOME (e.g. `fixed`), as
        // `docs/issues/_TEMPLATE.md`'s archive trigger prescribes for a bug file.
        // A status-only archived filter reads this row
        // as live; it must not count toward exposure.
        std::fs::create_dir_all(&archive_dir).unwrap();
        std::fs::write(&located_citer, "also see R-1\n").unwrap();
        let row = TestArtifactRowBuilder::new("old-bug")
            .with_abs_path(&located_citer)
            .with_status("fixed")
            .build();
        art_upsert(&cat, &row).unwrap();

        let deg = entry_indegree(
            &crate::librarian::read_door::ReadDoor::new(Vec::new()),
            &cat.conn,
        )
        .unwrap();
        assert_eq!(
            deg.get(&deg_key(&def, "R-1")).copied(),
            Some(1),
            "the archive/-located citer must not add exposure even though its status is \
         `fixed`, not `archived`: {deg:?}"
        );
    }

    #[tokio::test]
    async fn call_wires_a_live_entry_indegree_into_scan_conditional_past_due() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let led = tmp.path().join("led.md");
        seed_ledger(
            &cat,
            "led",
            &led,
            "## R-1 — exposed\n\n**Valid:** conditional — until the plan edit lands\n",
        );
        // EXPOSURE_THRESHOLD distinct citing files, each a unique definer-free citer, so
        // entry_indegree's real, computed-from-disk value clears the gate.
        for i in 0..EXPOSURE_THRESHOLD {
            let p = tmp.path().join(format!("citer-{i}.md"));
            seed_ledger(&cat, &format!("citer-{i}"), &p, "see R-1\n");
        }

        let ctx = checkout_ctx(cat, tmp.path());
        let out = call(&ctx, json!({})).await.unwrap();

        assert_eq!(
            out["summary"]["by_check"]["entry_conditional_past_due"],
            json!(1),
            "call() must wire a REAL entry_indegree into scan_conditional_past_due, not an \
         empty/placeholder map: {out:#?}"
        );
    }
    /// The exposure floor drops candidates; the report must say how many and name what the
    /// count ranges over (`docs/issues/archive/2026-10-16-doctor-exposure-floor-drops-worklist-rows-without-a-count.md`).
    ///
    /// Driven through `call()`, because the field lives in `summary` and the direct-scan
    /// boundary tests never build one. Each of the three floor-gated checks gets one
    /// below-floor CANDIDATE (R-2, D-1, U-1) and one above-floor row (R-1, D-2, U-2), so a
    /// count that tallied the wrong population fails by name rather than by luck. D-3 is
    /// dated but fresh, and R-4 declares `invariant`: neither is a candidate of any check,
    /// so a tally that counted "every entry below the floor" would read 5, not 3 per class.
    #[tokio::test]
    async fn call_counts_the_candidates_the_exposure_floor_withheld_and_names_its_scope() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let led = tmp.path().join("led.md");
        seed_ledger(
            &cat,
            "led",
            &led,
            "## R-1 — exposed conditional\n\n**Valid:** conditional — until the plan edit lands\n\n\
             ## R-2 — unexposed conditional\n\n**Valid:** conditional — until the other edit lands\n\n\
             ## R-4 — invariant\n\n**Valid:** invariant\n\n\
             ## D-1 — unexposed stale\n\n**Valid:** dated 2020-01-01\n\n\
             ## D-2 — exposed stale\n\n**Valid:** dated 2020-01-01\n\n\
             ## D-3 — unexposed but fresh\n\n**Valid:** dated 2999-01-01\n\n\
             ## U-1 — unexposed undeclared\n\nno declaration here\n\n\
             ## U-2 — exposed undeclared\n\nno declaration here either\n",
        );
        for i in 0..EXPOSURE_THRESHOLD {
            let p = tmp.path().join(format!("citer-{i}.md"));
            seed_ledger(&cat, &format!("citer-{i}"), &p, "see R-1 D-2 U-2\n");
        }

        let ctx = checkout_ctx(cat, tmp.path());
        let out = call(&ctx, json!({})).await.unwrap();

        for check in [
            "entry_conditional_past_due",
            "entry_dated_stale",
            "entry_cited_from_outside_but_undeclared",
        ] {
            assert_eq!(
                out["summary"]["by_check"][check],
                json!(1),
                "{check}: only the exposed row survives the floor: {out:#?}"
            );
        }
        assert_eq!(
            out["summary"]["below_exposure_floor"]["in_scope"]["entry_conditional_past_due"],
            json!(1),
            "R-2 is a conditional the floor withheld, and nothing else is: {out:#?}"
        );
        assert_eq!(
            out["summary"]["below_exposure_floor"]["in_scope"]["entry_dated_stale"],
            json!(1),
            "D-1 is the one past-horizon dated entry the floor withheld; D-3 is not a \
             candidate and must not be counted: {out:#?}"
        );
        assert_eq!(
            out["summary"]["below_exposure_floor"]["in_scope"]
                ["entry_cited_from_outside_but_undeclared"],
            json!(1),
            "U-1 is the one undeclared entry the floor withheld; R-4 declares a class and \
             is not a candidate: {out:#?}"
        );
        assert_eq!(
            out["summary"]["below_exposure_floor"]["floor"],
            json!(EXPOSURE_THRESHOLD),
            "the count is meaningless without the floor it is relative to: {out:#?}"
        );
        let scope = out["summary"]["below_exposure_floor"]["scope"]
            .as_str()
            .unwrap_or_default();
        assert!(
            scope.contains("in_scope")
                && scope.contains("out_of_scope")
                && scope.contains("catalog-wide"),
            "the field must name what the counts range over, and that they split by scope: \
             {out:#?}"
        );
        for check in [
            "entry_conditional_past_due",
            "entry_dated_stale",
            "entry_cited_from_outside_but_undeclared",
        ] {
            assert_eq!(
                out["summary"]["below_exposure_floor"]["out_of_scope"][check],
                json!(0),
                "no active project means everything is in scope: {check}: {out:#?}"
            );
        }
        let hint = out["catalog_health"]["hint"].as_str().unwrap_or_default();
        assert!(
            !hint.contains("exposure floor"),
            "every floor-gated check returned a row, so the worklists are being read as \
             worklists and the hint must stay silent (ADR 2026-08-27 clause 2): {hint}"
        );
    }
    /// The count must answer "how many of MY candidates did the floor withhold", so it splits
    /// by the active scope. `doctor` defaults to `Scope::Project`; an entry under another
    /// workspace's root is a withheld candidate of THAT workspace, not of this report.
    ///
    /// Rooted in a real project (`ctx_rooted_at`), unlike the test above, whose
    /// `current_project: None` resolves to `Scope::All` where `admit` is always true — a
    /// tally moved after `admit` would pass every `None`-rooted test. Here the sibling's three
    /// candidates are never admitted, so only a tally taken BEFORE `admit` and classified by
    /// `would_admit` can report them under `out_of_scope`.
    #[tokio::test]
    async fn call_splits_the_withheld_count_by_the_active_scope() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling = tmp.path().join("sibling");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "mine",
            &active_root.join("led.md"),
            "## R-2 — mine, unexposed conditional\n\n**Valid:** conditional — until my edit lands\n",
        );
        seed_ledger(
            &cat,
            "theirs",
            &sibling.join("led.md"),
            "## X-1 — theirs, conditional\n\n**Valid:** conditional — until their edit\n\n\
             ## X-2 — theirs, stale\n\n**Valid:** dated 2020-01-01\n\n\
             ## X-3 — theirs, undeclared\n\nno class\n",
        );

        let ctx = checkout_ctx(cat, &active_root);
        let out = call(&ctx, json!({})).await.unwrap();
        let floor = &out["summary"]["below_exposure_floor"];

        assert_eq!(
            floor["in_scope"]["entry_conditional_past_due"],
            json!(1),
            "R-2 is this project's withheld conditional: {out:#?}"
        );
        assert_eq!(
            floor["in_scope"]["entry_dated_stale"],
            json!(0),
            "the only dated candidate is the sibling's, so it must not inflate this \
             project's count: {out:#?}"
        );
        assert_eq!(
            floor["in_scope"]["entry_cited_from_outside_but_undeclared"],
            json!(0),
            "the only undeclared candidate is the sibling's: {out:#?}"
        );
        for check in [
            "entry_conditional_past_due",
            "entry_dated_stale",
            "entry_cited_from_outside_but_undeclared",
        ] {
            assert_eq!(
                floor["out_of_scope"][check],
                json!(1),
                "{check}: the sibling's withheld candidate is counted, apart: {out:#?}"
            );
        }
        // A candidate withheld for want of exposure was not refused for living elsewhere,
        // and `entry_validity_scoped_by_project` counts only the latter. Nothing above the
        // floor exists here to be scoped out, so that map must not exist at all.
        assert!(
            out["catalog_health"]["entry_validity_scoped_by_project"].is_null(),
            "withheld candidates must not leak into the scope-refusal map: {out:#?}"
        );

        // The hint fires for the check that returned nothing while in-scope candidates were
        // withheld, and names only that one: the sibling's dated/undeclared are not in scope.
        let hint = out["catalog_health"]["hint"].as_str().unwrap_or_default();
        assert!(
            hint.contains("entry_conditional_past_due (1)"),
            "an empty in-scope worklist beside withheld in-scope candidates must say so: {hint}"
        );
        assert!(
            !hint.contains("entry_dated_stale (")
                && !hint.contains("entry_cited_from_outside_but_undeclared ("),
            "out-of-scope candidates must not trigger the in-scope hint: {hint}"
        );
        assert!(
            hint.contains("at or above that floor") && !hint.contains("ABOVE"),
            "wording must agree with the scope string's `at or above`: {hint}"
        );
    }

    /// The withheld count is of ENTRIES. A duplicated heading yields two `EntrySection`
    /// instances sharing one exposure, and the two scans without a `seen_ids` dedup
    /// (`scan_conditional_past_due`, `scan_dated_stale`) would tally it twice. The REPORTED
    /// rows are left alone (`scan_entry_defined_twice` owns that anomaly), which the last two
    /// assertions pin so the dedup cannot creep into them.
    #[test]
    fn a_duplicated_heading_is_withheld_once_not_once_per_instance() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-3 — first\n\n**Valid:** conditional — one\n\n\
             ## R-3 — again\n\n**Valid:** conditional — two\n\n\
             ## D-3 — first\n\n**Valid:** dated 2020-01-01\n\n\
             ## D-3 — again\n\n**Valid:** dated 2020-01-01\n",
        );
        let new_scope = || {
            scope::DoctorScope::new(
                super::super::scope::Scope::All,
                &unscoped_ctx(),
                &unscoped_conn(),
            )
            .unwrap()
        };

        let none = std::collections::BTreeMap::new();
        let mut ds = new_scope();
        scan_conditional_past_due(&mut ds, &cat.conn, &none).unwrap();
        scan_dated_stale(&mut ds, &cat.conn, &none, i64::MAX / 2).unwrap();
        assert_eq!(
            ds.below_floor_in_scope().get("entry_conditional_past_due"),
            Some(&1),
            "two `## R-3` headings are one entry: {:?}",
            ds.below_floor_in_scope()
        );
        assert_eq!(
            ds.below_floor_in_scope().get("entry_dated_stale"),
            Some(&1),
            "two `## D-3` headings are one entry: {:?}",
            ds.below_floor_in_scope()
        );

        let mut above = std::collections::BTreeMap::new();
        above.insert(deg_key(&p, "R-3"), EXPOSURE_THRESHOLD);
        above.insert(deg_key(&p, "D-3"), EXPOSURE_THRESHOLD);
        let mut ds = new_scope();
        assert_eq!(
            scan_conditional_past_due(&mut ds, &cat.conn, &above)
                .unwrap()
                .len(),
            2,
            "reported rows are NOT deduplicated by this change"
        );
        assert_eq!(
            scan_dated_stale(&mut ds, &cat.conn, &above, i64::MAX / 2)
                .unwrap()
                .len(),
            2,
            "reported rows are NOT deduplicated by this change"
        );
    }

    /// Missing-deliverable fix (2026-09-09 review, brief Step 1): the MEMBER-level case
    /// that `call_accumulates_scoped_out_counts_per_root_across_checks_and_keeps_roots_distinct`
    /// does not reach. That test proves the AGGREGATE (`entry_validity_scoped_by_project`'s
    /// per-root tallies) is populated; it says nothing about what happens to one entry that
    /// IS reported. This test proves the other half: a reported, in-project entry's own
    /// `detail` exposure figure is the GLOBAL count — including citers outside the active
    /// project — never the in-project-only subset, even though the worklist itself narrows
    /// to the active project (Ruling 17: the worklist scopes, the metric does not).
    ///
    /// Constructed so the claim is falsifiable rather than merely plausible: R-90 gets only
    /// `EXPOSURE_THRESHOLD - 3` in-project citers, which alone would sit BELOW
    /// `EXPOSURE_THRESHOLD` and never clear the gate at all — so if exposure were scoped to
    /// the active project (the defect this guards against), R-90 would not be reported here,
    /// full stop, rather than being reported with a merely-wrong number. It clears the gate,
    /// and is reported, only because 3 more citers OUTSIDE the active project push the real
    /// (global) `entry_indegree` count up to exactly `EXPOSURE_THRESHOLD`. Its `detail` must
    /// then read `(exposure {EXPOSURE_THRESHOLD})`, not `(exposure {EXPOSURE_THRESHOLD - 3})`.
    #[tokio::test]
    async fn the_validity_family_narrows_its_worklist_but_not_its_exposure_metric() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling_root).unwrap();
        let cat = Catalog::open_in_memory().unwrap();

        let led = active_root.join("led.md");
        seed_ledger(
            &cat,
            "led",
            &led,
            "## R-90 — worklist narrows, metric does not\n\n\
             **Valid:** conditional — until the plan edit lands\n",
        );

        // In-project citers alone: below EXPOSURE_THRESHOLD, would never clear the gate on
        // their own.
        const {
            assert!(
                EXPOSURE_THRESHOLD >= 3,
                "fixture assumes room for an in-project-only count strictly below the threshold"
            );
        };
        for i in 0..(EXPOSURE_THRESHOLD - 3) {
            let p = active_root.join(format!("in-citer-{i}.md"));
            seed_ledger(&cat, &format!("in-citer-{i}"), &p, "see R-90\n");
        }
        // Foreign citers: the remaining 3, which only the GLOBAL exposure count sees.
        for i in 0..3 {
            let p = sibling_root.join(format!("out-citer-{i}.md"));
            seed_ledger(&cat, &format!("out-citer-{i}"), &p, "see R-90\n");
        }

        let ctx = checkout_ctx(cat, &active_root);
        let out = call(&ctx, json!({})).await.unwrap();

        assert_eq!(
            out["summary"]["by_check"]["entry_conditional_past_due"],
            json!(1),
            "R-90 must be reported at all — it clears the gate ONLY because foreign citers \
         count toward its exposure: {out:#?}"
        );
        let violations = out["violations"].as_array().unwrap();
        let v = violations
            .iter()
            .find(|v| v["check"] == "entry_conditional_past_due")
            .unwrap_or_else(|| panic!("expected one entry_conditional_past_due row: {out:#?}"));
        let detail = v["detail"].as_str().unwrap();
        assert!(
            detail.contains(&format!("exposure {EXPOSURE_THRESHOLD}")),
            "the reported exposure figure must be the GLOBAL count ({EXPOSURE_THRESHOLD}), not \
         the in-project-only subset ({}): {detail:?}",
            EXPOSURE_THRESHOLD - 3
        );
    }

    #[test]
    fn conditional_past_due_does_not_report_a_row_under_a_sibling_root() {
        // Fix Round 2, M1: the scoping guard survived deletion because every scoping
        // test for this check only exercised the `None` (no active project) arm.
        // Mirrors `cited_but_undeclared_does_not_report_a_row_under_a_sibling_root`,
        // plus an in-scope entry so the guard's INCLUDE direction is pinned too.
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling_root).unwrap();
        let cat = Catalog::open_in_memory().unwrap();

        let in_scope = active_root.join("led.md");
        seed_ledger(
            &cat,
            "in-scope-led",
            &in_scope,
            "## R-80 — in scope\n\n**Valid:** conditional — until X\n",
        );
        let out_of_scope = sibling_root.join("led.md");
        seed_ledger(
            &cat,
            "out-of-scope-led",
            &out_of_scope,
            "## R-81 — out of scope\n\n**Valid:** conditional — until Y\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&in_scope, "R-80"), EXPOSURE_THRESHOLD + 3);
        deg.insert(deg_key(&out_of_scope, "R-81"), EXPOSURE_THRESHOLD + 3);

        let ctx = ctx_rooted_at(cat, &active_root);
        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let v = {
            let cat = ctx.catalog.lock();
            scan_conditional_past_due(&mut ds, &cat.conn, &deg).unwrap()
        };
        let scoped_out = ds
            .scoped_out()
            .get("entry_conditional_past_due")
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            v.len(),
            1,
            "only the entry under the project root may be reported: {v:#?}"
        );
        assert_eq!(v[0].artifact_id.as_deref(), Some("in-scope-led"), "{v:#?}");
        assert_eq!(
            scoped_out.values().sum::<usize>(),
            1,
            "the sibling-root row must be COUNTED as scoped out, not silently dropped: \
         {scoped_out:?}"
        );
    }

    // ---- scan_dated_stale -----------------------------------------------------------

    #[test]
    fn dated_stale_ranks_by_exposure_descending() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-1 — low\n\n**Valid:** dated 2020-01-01\n\n\
         ## R-2 — high\n\n**Valid:** dated 2020-01-01\n\n\
         ## R-3 — fresh\n\n**Valid:** dated 2999-01-01\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-1"), 6usize);
        deg.insert(deg_key(&p, "R-2"), 40usize);
        deg.insert(deg_key(&p, "R-3"), 99usize);

        // 2026-08-20 as days since epoch.
        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_dated_stale(&mut ds, &cat.conn, &deg, 20_685).unwrap();
        let ids: Vec<String> = v
            .iter()
            .map(|x| x.detail.split_whitespace().next().unwrap().to_string())
            .collect();
        assert_eq!(
            ids,
            vec!["R-2", "R-1"],
            "R-3 is inside the horizon; the rest are ordered by exposure, because an \
         unranked list of every dated entry will be ignored: {v:#?}"
        );

        // The whole point of `detail` is that a reader can adjudicate without
        // reopening the file — pin its content, not just membership/order. 2020-01-01
        // to 2026-08-20 (epoch day 20_685) is 2423 days, verified independently via
        // `python3 -c "(date(2026,8,20)-date(2020,1,1)).days"`.
        assert!(
            v[0].detail.contains("R-2 dated 2020-01-01"),
            "detail must name the entry and its declared date: {:?}",
            v[0].detail
        );
        assert!(
            v[0].detail.contains("2423d old"),
            "detail must carry the computed age in days: {:?}",
            v[0].detail
        );
        assert!(
            v[0].detail.contains("exposure 40"),
            "detail must carry the exposure count: {:?}",
            v[0].detail
        );
        assert!(
            v[1].detail.contains("R-1 dated 2020-01-01"),
            "{:?}",
            v[1].detail
        );
        assert!(v[1].detail.contains("2423d old"), "{:?}", v[1].detail);
        assert!(v[1].detail.contains("exposure 6"), "{:?}", v[1].detail);
    }

    #[test]
    fn dated_stale_breaks_exposure_ties_deterministically_not_by_sort_stability() {
        // 33 entries alternating EXPOSURE_THRESHOLD / EXPOSURE_THRESHOLD+1 — the
        // reviewer-confirmed shape that actually manifests `sort_unstable_by_key`
        // reordering equal keys (N=2, a 40/300-entry homogeneous block, and a
        // 62-entry permutation with one embedded pair all failed to reproduce it).
        // IDs are two-digit (R-10..R-42) so lexicographic string order equals numeric
        // order, keeping the expected assertion hand-verifiable.
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();

        let mut text = String::new();
        let mut deg = std::collections::BTreeMap::new();
        let mut expected_evens = Vec::new();
        let mut expected_odds = Vec::new();
        for id in 10..=42 {
            text.push_str(&format!("## R-{id} — e\n\n**Valid:** dated 2020-01-01\n\n"));
            if id % 2 == 0 {
                deg.insert(deg_key(&p, format!("R-{id}")), EXPOSURE_THRESHOLD + 1);
                expected_evens.push(format!("R-{id}"));
            } else {
                deg.insert(deg_key(&p, format!("R-{id}")), EXPOSURE_THRESHOLD);
                expected_odds.push(format!("R-{id}"));
            }
        }
        seed_ledger(&cat, "led", &p, &text);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_dated_stale(&mut ds, &cat.conn, &deg, 20_685).unwrap();
        assert_eq!(v.len(), 33);
        let got: Vec<String> = v
            .iter()
            .map(|x| x.detail.split_whitespace().next().unwrap().to_string())
            .collect();
        let mut expected = expected_evens;
        expected.extend(expected_odds);
        assert_eq!(
            got, expected,
            "the higher-exposure tier (evens) must come first, each tier ascending by \
         id — a total (Reverse(exposure), path, id) sort key, not encounter order \
         or a stable-sort accident: {v:#?}"
        );
    }

    #[test]
    fn dated_stale_horizon_gate_fires_exactly_at_the_line_not_one_day_short() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        // 2026-08-20 (epoch day 20_685) minus 30 days = 2026-07-21 (epoch day 20_655).
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-9 — at the line\n\n**Valid:** dated 2026-07-21\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-9"), EXPOSURE_THRESHOLD);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert_eq!(
            scan_dated_stale(&mut ds, &cat.conn, &deg, 20_685)
                .unwrap()
                .len(),
            1,
            "age == VALIDITY_HORIZON_DAYS must fire — the gate is `<`, not `<=`"
        );
        // One day younger (age 29, "today" = 2026-08-19) must NOT fire.
        assert!(
            scan_dated_stale(&mut ds, &cat.conn, &deg, 20_684)
                .unwrap()
                .is_empty(),
            "one day inside the horizon must not fire"
        );
    }

    #[test]
    fn dated_stale_fires_exactly_at_the_exposure_threshold() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-4 — at the line\n\n**Valid:** dated 2020-01-01\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-4"), EXPOSURE_THRESHOLD);
        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert_eq!(
            scan_dated_stale(&mut ds, &cat.conn, &deg, 20_685)
                .unwrap()
                .len(),
            1,
            "exposure == EXPOSURE_THRESHOLD must fire — the gate is `<`, not `<=`"
        );

        deg.insert(deg_key(&p, "R-4"), EXPOSURE_THRESHOLD - 1);
        assert!(
            scan_dated_stale(&mut ds, &cat.conn, &deg, 20_685)
                .unwrap()
                .is_empty(),
            "one below the threshold must not fire"
        );
    }

    #[test]
    fn dated_stale_treats_a_token_absent_from_indegree_as_zero_exposure() {
        // `indegree.get(&s.id).copied().unwrap_or(0)` is the MAJORITY branch: only 168
        // of 2869 live sections clear the exposure gate, so most tokens are entirely
        // ABSENT from the map (not present-with-zero) — `entry_indegree` omits uncited
        // and ambiguous tokens rather than inserting a zero for them. `deg` below never
        // mentions "R-51" at all, pinning that the fallback for a missing key is 0
        // (below the gate), not `usize::MAX` or anything else that would put every
        // uncited entry above the gate.
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-51 — never mentioned in indegree\n\n**Valid:** dated 2020-01-01\n",
        );

        // A populated but unrelated map — the absence of the KEY "R-51" is what's under
        // test, not an empty map that could pass for an unrelated reason.
        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-99"), EXPOSURE_THRESHOLD + 50);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_dated_stale(&mut ds, &cat.conn, &deg, 20_685)
                .unwrap()
                .is_empty(),
            "a token with no entry in `indegree` at all must be treated as zero \
         exposure, not skip the gate"
        );
    }

    #[test]
    fn dated_stale_does_not_read_a_nested_childs_declaration_as_the_parents() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        // PV-3 (the parent, level 3) declares nothing itself; its nested child PV-9
        // (level 4) sits WHOLLY inside PV-3's section text and declares `dated`.
        seed_ledger(
            &cat,
            "led",
            &p,
            "### PV-3 — parent, no declaration of its own\n\n\
         prose about the parent\n\n\
         #### PV-9 — nested child\n\n\
         **Valid:** dated 2020-01-01\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "PV-3"), EXPOSURE_THRESHOLD);
        deg.insert(deg_key(&p, "PV-9"), EXPOSURE_THRESHOLD);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_dated_stale(&mut ds, &cat.conn, &deg, 20_685).unwrap();
        assert_eq!(
            v.len(),
            1,
            "PV-3 declares nothing of its own and must not inherit PV-9's declaration: {v:#?}"
        );
        assert!(v[0].detail.contains("PV-9"));
    }

    #[test]
    fn dated_stale_ignores_invariant_and_conditional_declarations() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-5 — invariant\n\n**Valid:** invariant\n\n\
         ## R-6 — conditional\n\n**Valid:** conditional — until something happens\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-5"), EXPOSURE_THRESHOLD);
        deg.insert(deg_key(&p, "R-6"), EXPOSURE_THRESHOLD);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_dated_stale(&mut ds, &cat.conn, &deg, 20_685)
                .unwrap()
                .is_empty(),
            "an invariant or conditional declaration is not this check's business — only \
         `dated` is"
        );
    }

    #[test]
    fn dated_stale_swallows_a_malformed_valid_line_rather_than_reporting_it() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-7 — malformed\n\n**Valid:** not-a-real-class\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-7"), EXPOSURE_THRESHOLD);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_dated_stale(&mut ds, &cat.conn, &deg, 20_685)
                .unwrap()
                .is_empty(),
            "a malformed declaration is `validity_unparseable`'s finding, not this check's"
        );
    }

    #[test]
    fn dated_stale_skips_a_shape_valid_but_calendar_invalid_date() {
        // `parse_validity` now rejects a calendar-impossible date at declaration time
        // (Fix Round 3, X-2 Half A) — these two never reach `iso_to_epoch_days` at all;
        // `parse_validity(&declared)` itself returns `Err`, so `scan_dated_stale`'s
        // `let Ok(Some(Validity::Dated(iso))) = ... else { continue }` guard swallows
        // them the same way it swallows any other malformed declaration. This test only
        // pins the negative half — that `scan_dated_stale` stays silent on them, not
        // reported or panicked on. The positive half — that they ARE reported, by
        // `scan_validity_unparseable` — is pinned separately by
        // `validity_unparseable_reports_the_calendar_invalid_dates_dated_stale_skips`,
        // because a test that only asserts absence here cannot distinguish "correctly
        // routed elsewhere" from "still invisible", which is exactly the bug this round
        // fixes
        // (docs/issues/archive/2026-08-20-impossible-date-hides-a-statement-from-every-check.md).
        //
        // R-8's `2020-13-45` is a COMPOSITE violation — month 13 is out of 1..12 AND day
        // 45 is out of 1..31 — so a merely range-checked parser (reject month > 12, day
        // > 31) would also reject it; it cannot distinguish a real calendar check from a
        // range check. R-9's `2026-02-30` is the discriminating case: day 30 is inside
        // the generic 1..31 range, but no February has a 30th regardless of leap year —
        // only a real calendar (`chrono::NaiveDate`) knows that.
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-8 — impossible date\n\n**Valid:** dated 2020-13-45\n\n\
                 ## R-9 — range-valid but no such day\n\n**Valid:** dated 2026-02-30\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-8"), EXPOSURE_THRESHOLD);
        deg.insert(deg_key(&p, "R-9"), EXPOSURE_THRESHOLD);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_dated_stale(&mut ds, &cat.conn, &deg, 20_685)
                .unwrap()
                .is_empty(),
            "both a composite-invalid and a range-valid-but-calendar-invalid date must \
                 be skipped, not reported or panicked on"
        );
    }

    #[test]
    fn validity_unparseable_reports_the_calendar_invalid_dates_dated_stale_skips() {
        // The positive half of the test above. `scan_dated_stale` staying silent on
        // R-8/R-9 is consistent with EITHER "correctly routed to
        // `scan_validity_unparseable`" or "still invisible to everything" — the exact
        // ambiguity that let
        // docs/issues/archive/2026-08-20-impossible-date-hides-a-statement-from-every-check.md
        // ship undetected. This asserts the first reading is the true one: both R-8 and
        // R-9 ARE reported, by name, here. `scan_validity_unparseable` is ungated on
        // exposure, so no `indegree` map is seeded or needed.
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-8 — impossible date\n\n**Valid:** dated 2020-13-45\n\n\
                 ## R-9 — range-valid but no such day\n\n**Valid:** dated 2026-02-30\n",
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let violations = scan_validity_unparseable(&mut ds, &cat.conn).unwrap();
        let ids: Vec<&str> = violations.iter().map(|v| v.path.as_str()).collect();
        assert_eq!(
            violations.len(),
            2,
            "both R-8 and R-9 must be reported, not just one: {violations:?}"
        );
        assert!(
            violations.iter().all(|v| v.check == "validity_unparseable"),
            "wrong check name: {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|v| v.detail.contains("R-8") && v.detail.contains("not an ISO date")),
            "R-8 must be reported with the parser's own error text: {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|v| v.detail.contains("R-9") && v.detail.contains("not an ISO date")),
            "R-9 must be reported with the parser's own error text: {violations:?}"
        );
        assert!(
            ids.iter().all(|p| p.contains("led.md")),
            "both rows must carry the seeded path: {violations:?}"
        );
    }

    /// The remediation text `parse_validity` already builds must reach the report.
    ///
    /// `RecoverableError` carries BOTH a `message` (what is wrong) and a `hint` (how to
    /// fix it), and every arm of `parse_validity` populates the hint with [`FORMS`].
    /// Until 2026-08-20 this check interpolated `err.message` alone, so an agent was told
    /// its `**Valid:**` line was malformed and never told what a well-formed one looks
    /// like — with the fix text sitting one field away, already written, in the same
    /// struct. That is the failure this pins: not that the check fires, which
    /// `validity_unparseable_reports_the_calendar_invalid_dates_dated_stale_skips`
    /// already covers, but that its detail is SELF-TEACHING.
    ///
    /// Asserted on the three class names literally, not on `FORMS` itself: comparing the
    /// detail against the same const that built it passes even if that const is gutted to
    /// an empty string. The literals are what an agent actually needs to read.
    #[test]
    fn validity_unparseable_detail_carries_the_parsers_remediation_hint() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-1 — calendar-invalid date\n\n**Valid:** dated 2026-02-30\n\n\
         ## R-2 — condition nobody named\n\n**Valid:** conditional\n\n\
         ## R-3 — unknown class\n\n**Valid:** conditionally speaking\n",
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let violations = scan_validity_unparseable(&mut ds, &cat.conn).unwrap();
        assert_eq!(
            violations.len(),
            3,
            "all three malformed shapes must be reported: {violations:#?}"
        );

        for v in &violations {
            for form in ["invariant", "dated YYYY-MM-DD", "conditional"] {
                assert!(
                    v.detail.contains(form),
                    "every malformed-declaration row must name the three valid forms so the \
                 reader can fix it without leaving the report; {form:?} missing from: {:?}",
                    v.detail
                );
            }
        }

        // The per-arm hint, not just the shared FORMS tail — R-1's hint is the only one
        // that names the ISO layout, so a mutation collapsing all three arms onto one
        // generic hint would still pass the loop above.
        let r1 = violations
            .iter()
            .find(|v| v.detail.contains("R-1"))
            .expect("R-1 must be reported");
        assert!(
            r1.detail.contains("Use `dated YYYY-MM-DD`"),
            "the date arm's own remediation hint must survive into the detail: {:?}",
            r1.detail
        );
        let r2 = violations
            .iter()
            .find(|v| v.detail.contains("R-2"))
            .expect("R-2 must be reported");
        assert!(
            r2.detail.contains("Name the event that ends validity"),
            "the bare-conditional arm's own remediation hint must survive into the \
         detail: {:?}",
            r2.detail
        );

        // The message half must not have been displaced by the hint.
        assert!(
            r1.detail.contains("not an ISO date"),
            "the parser's error message must still be present alongside the hint: {:?}",
            r1.detail
        );
    }

    #[test]
    fn validity_unparseable_skips_an_archived_definer_located_under_archive_path() {
        // Mirrors `conditional_past_due_skips_an_archived_definer_located_under_archive_path`
        // — same guard (`row_is_archived`), same MF-2 precedent. Fix Round 3 mutation M1:
        // deleting this skip is a confirmed-surviving mutation without this test.
        let tmp = tempfile::tempdir().unwrap();
        let archive_dir = tmp.path().join("archive");
        let p = archive_dir.join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-61 — archived by path\n\n**Valid:** dated 2026-02-30\n",
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_validity_unparseable(&mut ds, &cat.conn)
                .unwrap()
                .is_empty(),
            "a definer located under an /archive/ path segment must not be reported, \
         even though its declaration is malformed"
        );
    }

    #[test]
    fn validity_unparseable_does_not_read_a_nested_childs_declaration_as_the_parents() {
        // Mirrors `conditional_past_due_does_not_read_a_nested_childs_declaration_as_the_parents`.
        // PV-2 (parent, level 3) declares nothing itself; its nested child PV-8 (level 4)
        // sits WHOLLY inside PV-2's section text and carries a MALFORMED declaration.
        // Without truncation (`declared_section_text`), PV-2's untruncated text would also
        // contain PV-8's malformed line, and `parse_validity`'s first-line rule would read
        // it as PV-2's OWN declaration too — reporting PV-2 a second time for a defect
        // that is actually PV-8's alone. Fix Round 3 mutation M3: swapping
        // `declared_section_text` for `s.text` is a confirmed-surviving mutation without
        // this test.
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "### PV-2 — parent, no declaration of its own\n\n\
         prose about the parent\n\n\
         #### PV-8 — nested child\n\n\
         **Valid:** dated 2026-02-30\n",
        );

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_validity_unparseable(&mut ds, &cat.conn).unwrap();
        assert_eq!(
            v.len(),
            1,
            "PV-2 declares nothing of its own and must not inherit PV-8's malformed \
         declaration: {v:#?}"
        );
        assert!(v[0].detail.contains("PV-8"), "{v:#?}");
    }

    #[tokio::test]
    async fn call_wires_in_validity_unparseable_and_scopes_it_like_its_siblings() {
        // Fix Round 3 mutation M5: dropping the `scan_validity_unparseable` call from
        // `call()` is a confirmed-surviving mutation without an end-to-end test —
        // `validity_unparseable_reports_the_calendar_invalid_dates_dated_stale_skips`
        // calls the scan function directly and cannot see whether `call()` wires it in.
        // This also exercises the scope guard end-to-end (Fix Round 3 mutation M2): a
        // malformed declaration OUTSIDE the active project must be scoped out, contributing
        // to `entry_validity_scoped_by_project` rather than the report, same as its three
        // siblings.
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling_root).unwrap();
        let cat = Catalog::open_in_memory().unwrap();

        // Malformed, INSIDE the active project — must be reported.
        let inside = active_root.join("led.md");
        seed_ledger(
            &cat,
            "led-inside",
            &inside,
            "## R-70 — inside, malformed\n\n**Valid:** dated 2026-02-30\n",
        );
        // Malformed, OUTSIDE the active project — must be scoped out, not reported.
        let outside = sibling_root.join("led.md");
        seed_ledger(
            &cat,
            "led-outside",
            &outside,
            "## R-71 — outside, malformed\n\n**Valid:** dated 2026-99-99\n",
        );

        let ctx = checkout_ctx(cat, &active_root);
        let out = call(&ctx, json!({})).await.unwrap();

        assert_eq!(
            out["summary"]["by_check"]["validity_unparseable"],
            json!(1),
            "the in-project malformed declaration must be reported by name: {out:#?}"
        );
        let violations = out["violations"].as_array().unwrap();
        assert!(
            violations
                .iter()
                .filter(|v| v["check"] == "validity_unparseable")
                .all(|v| v["detail"].as_str().unwrap().contains("R-70")),
            "only R-70 (in-project) may appear, never R-71 (out-of-project): {out:#?}"
        );
        assert!(
            out["catalog_health"]["entry_validity_scoped_by_project"]
                .as_object()
                .is_some_and(|m| !m.is_empty()),
            "R-71 must be ANNOUNCED as scoped out, not silently dropped: {out:#?}"
        );
    }

    #[test]
    fn dated_stale_skips_an_archived_definer_located_under_archive_path() {
        let tmp = tempfile::tempdir().unwrap();
        let archive_dir = tmp.path().join("archive");
        let p = archive_dir.join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-62 — archived by path\n\n**Valid:** dated 2020-01-01\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-62"), EXPOSURE_THRESHOLD + 3);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_dated_stale(&mut ds, &cat.conn, &deg, 20_685)
                .unwrap()
                .is_empty(),
            "a definer located under an /archive/ path segment must not be reported \
         even though its exposure and age both clear the gate"
        );
    }

    #[test]
    fn dated_stale_reports_only_the_active_twin_when_a_token_has_an_archived_definer() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let active = tmp.path().join("active.md");
        let archived = tmp.path().join("archived.md");
        seed_ledger(
            &cat,
            "active",
            &active,
            "## R-63 — active twin\n\n**Valid:** dated 2020-01-01\n",
        );
        std::fs::write(
            &archived,
            "## R-63 — archived twin\n\n**Valid:** dated 2020-01-01\n",
        )
        .unwrap();
        let row = TestArtifactRowBuilder::new("archived")
            .with_abs_path(&archived)
            .with_status("archived")
            .build();
        art_upsert(&cat, &row).unwrap();

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&active, "R-63"), EXPOSURE_THRESHOLD + 3);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_dated_stale(&mut ds, &cat.conn, &deg, 20_685).unwrap();
        assert_eq!(
            v.len(),
            1,
            "R-63 is defined in both an active and an archived file; only the active \
         one may be reported: {v:#?}"
        );
        assert_eq!(v[0].artifact_id, Some("active".to_string()));
    }

    #[tokio::test]
    async fn call_wires_a_live_entry_indegree_into_scan_dated_stale() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let led = tmp.path().join("led.md");
        seed_ledger(
            &cat,
            "led",
            &led,
            "## R-1 — exposed\n\n**Valid:** dated 2000-01-01\n",
        );
        // EXPOSURE_THRESHOLD distinct citing files, each a unique definer-free citer, so
        // entry_indegree's real, computed-from-disk value clears the gate.
        for i in 0..EXPOSURE_THRESHOLD {
            let p = tmp.path().join(format!("citer-{i}.md"));
            seed_ledger(&cat, &format!("citer-{i}"), &p, "see R-1\n");
        }

        let ctx = checkout_ctx(cat, tmp.path());
        let out = call(&ctx, json!({})).await.unwrap();

        assert_eq!(
            out["summary"]["by_check"]["entry_dated_stale"],
            json!(1),
            "call() must wire a REAL entry_indegree, and a real `today`, into \
             scan_dated_stale, not an empty/placeholder map: {out:#?}"
        );
    }

    #[test]
    fn dated_stale_does_not_report_a_row_under_a_sibling_root() {
        // Fix Round 2, M2: same gap as M1 — every scoping test for this check only
        // exercised the `None` (no active project) arm. Mirrors
        // `conditional_past_due_does_not_report_a_row_under_a_sibling_root`.
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling_root).unwrap();
        let cat = Catalog::open_in_memory().unwrap();

        let in_scope = active_root.join("led.md");
        seed_ledger(
            &cat,
            "in-scope-led",
            &in_scope,
            "## R-82 — in scope\n\n**Valid:** dated 2020-01-01\n",
        );
        let out_of_scope = sibling_root.join("led.md");
        seed_ledger(
            &cat,
            "out-of-scope-led",
            &out_of_scope,
            "## R-83 — out of scope\n\n**Valid:** dated 2020-01-01\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&in_scope, "R-82"), EXPOSURE_THRESHOLD + 3);
        deg.insert(deg_key(&out_of_scope, "R-83"), EXPOSURE_THRESHOLD + 3);

        let ctx = ctx_rooted_at(cat, &active_root);
        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let v = {
            let cat = ctx.catalog.lock();
            // 2026-08-20 as days since epoch — matches the other `scan_dated_stale`
            // tests in this file, well past VALIDITY_HORIZON_DAYS for a 2020 date.
            scan_dated_stale(&mut ds, &cat.conn, &deg, 20_685).unwrap()
        };
        assert_eq!(
            v.len(),
            1,
            "only the entry under the project root may be reported: {v:#?}"
        );
        assert_eq!(v[0].artifact_id.as_deref(), Some("in-scope-led"), "{v:#?}");
        let scoped_out = ds
            .scoped_out()
            .get("entry_dated_stale")
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            scoped_out.values().sum::<usize>(),
            1,
            "the sibling-root row must be COUNTED as scoped out, not silently dropped: \
         {scoped_out:?}"
        );
    }

    // ---- scan_cited_but_undeclared ---------------------------------------------------

    #[test]
    fn cited_but_undeclared_reports_load_bearing_entries_with_no_class() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-1 — declared\n\n**Valid:** invariant\n\n\
         ## R-2 — undeclared but load-bearing\n\nprose with no class\n\n\
         ## R-3 — undeclared and unread\n\nalso nothing\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-1"), 20usize);
        deg.insert(deg_key(&p, "R-2"), 20usize);
        deg.insert(deg_key(&p, "R-3"), 1usize);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_cited_but_undeclared(&mut ds, &cat.conn, &deg).unwrap();
        assert_eq!(
            v.len(),
            1,
            "R-1 declares a class; R-3 is below the gate: {v:#?}"
        );
        assert!(v[0].detail.contains("R-2"));
        assert_eq!(v[0].check, "entry_cited_from_outside_but_undeclared");
        assert!(
            !v[0].detail.contains("promoted"),
            "this check must never claim to know WHY an entry is cited — a promotion, \
         an eval-fixture list and a kin reference are syntactically identical"
        );
    }

    /// "Add one" is not actionable unless the row says what "one" is.
    ///
    /// This check has no `RecoverableError` to draw a hint from — the entry declares
    /// nothing, so nothing failed to parse — which is exactly why the forms have to be
    /// named explicitly here. Until 2026-08-20 the detail ended `— add one`, and the two
    /// most natural guesses at what to add (a bare `conditional`, or free text) are
    /// precisely the shapes `parse_validity` refuses, so following this row's advice
    /// converted an `entry_cited_from_outside_but_undeclared` row into a
    /// `validity_unparseable` one.
    ///
    /// Asserted on the literals rather than on [`FORMS`] for the same reason as
    /// `validity_unparseable_detail_carries_the_parsers_remediation_hint`: a const
    /// compared against itself pins nothing.
    #[test]
    fn cited_but_undeclared_detail_names_the_three_forms() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-2 — undeclared but load-bearing\n\nprose with no class\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-2"), 20usize);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_cited_but_undeclared(&mut ds, &cat.conn, &deg).unwrap();
        assert_eq!(v.len(), 1, "R-2 is load-bearing and undeclared: {v:#?}");
        for form in ["invariant", "dated YYYY-MM-DD", "conditional"] {
            assert!(
                v[0].detail.contains(form),
                "a row telling an author to \"add one\" must name the three forms it will \
             accept, or the likeliest guesses are the ones the parser refuses; \
             {form:?} missing from: {:?}",
                v[0].detail
            );
        }
        assert!(
            !v[0].detail.contains("promoted"),
            "naming the forms must not have reintroduced a claim about WHY the entry is \
         cited"
        );
    }

    #[test]
    fn cited_but_undeclared_fires_exactly_at_the_exposure_threshold() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-4 — at the line\n\nno class declared\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-4"), EXPOSURE_THRESHOLD);
        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert_eq!(
            scan_cited_but_undeclared(&mut ds, &cat.conn, &deg)
                .unwrap()
                .len(),
            1,
            "exposure == EXPOSURE_THRESHOLD must fire — the gate is `<`, not `<=`"
        );

        deg.insert(deg_key(&p, "R-4"), EXPOSURE_THRESHOLD - 1);
        assert!(
            scan_cited_but_undeclared(&mut ds, &cat.conn, &deg)
                .unwrap()
                .is_empty(),
            "one below the threshold must not fire"
        );
    }

    #[test]
    fn scan_cited_but_undeclared_dedupes_repeated_heading_instances_of_one_entry_id() {
        // Reproduction of 7a37ff8972b8bb38: a file with two headings defining the SAME
        // entry id (a duplicate-heading instance, not two distinct entries) must report
        // ONE violation, not one per heading instance.
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## A-38 — first\n\nno class declared\n\n## A-38 — duplicate heading\n\nno class declared either\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "A-38"), EXPOSURE_THRESHOLD);
        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let violations = scan_cited_but_undeclared(&mut ds, &cat.conn, &deg).unwrap();
        assert_eq!(
            violations.len(),
            1,
            "two duplicate-heading instances of one entry id must report ONE violation, \
                 not one per heading instance: {violations:?}"
        );
    }

    #[test]
    fn cited_but_undeclared_does_not_read_a_nested_childs_declaration_as_the_parents() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        // PV-2 (the parent) declares nothing itself; its nested child PV-8 sits WHOLLY
        // inside PV-2's section text and DOES declare a class. Without truncating with
        // `declared_section_text`, `parse_validity(s.text)` would read PV-8's declaration
        // as PV-2's own and PV-2 would wrongly stop being reported as undeclared — the
        // unsafe direction for THIS check (under-reporting a load-bearing gap), the
        // mirror image of the unsafe direction for `scan_conditional_past_due` /
        // `scan_dated_stale` (over-claiming a class nobody declared).
        seed_ledger(
            &cat,
            "led",
            &p,
            "### PV-2 — parent, no declaration of its own\n\n\
         prose about the parent\n\n\
         #### PV-8 — nested child\n\n\
         **Valid:** invariant\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "PV-2"), EXPOSURE_THRESHOLD);
        deg.insert(deg_key(&p, "PV-8"), EXPOSURE_THRESHOLD);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_cited_but_undeclared(&mut ds, &cat.conn, &deg).unwrap();
        assert_eq!(
            v.len(),
            1,
            "PV-2 declares nothing of its own and must still be reported despite PV-8's \
         nested declaration; PV-8 itself declares invariant and must not appear: {v:#?}"
        );
        assert!(v[0].detail.contains("PV-2"));
    }

    #[test]
    fn cited_but_undeclared_swallows_a_malformed_valid_line_rather_than_reporting_it() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-7 — malformed\n\n**Valid:** not-a-real-class\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-7"), EXPOSURE_THRESHOLD);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_cited_but_undeclared(&mut ds, &cat.conn, &deg)
                .unwrap()
                .is_empty(),
            "a malformed declaration is `validity_unparseable`'s finding, not this \
         check's — it is not the same thing as declaring nothing"
        );
    }

    #[test]
    fn cited_but_undeclared_treats_a_token_absent_from_indegree_as_zero_exposure() {
        // Same defect class pinned for `scan_conditional_past_due` and
        // `scan_dated_stale`: `entry_indegree` omits uncited/ambiguous tokens rather
        // than inserting a zero for them, so the missing-key branch of `unwrap_or(0)`
        // is the majority case in the live corpus, not an edge case.
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-52 — never mentioned in indegree\n\nno class declared\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-98"), EXPOSURE_THRESHOLD + 50);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_cited_but_undeclared(&mut ds, &cat.conn, &deg)
                .unwrap()
                .is_empty(),
            "a token with no entry in `indegree` at all must be treated as zero \
         exposure, not skip the gate"
        );
    }

    #[test]
    fn cited_but_undeclared_ignores_entries_that_declare_any_class() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-10 — invariant\n\n**Valid:** invariant\n\n\
         ## R-11 — dated\n\n**Valid:** dated 2020-01-01\n\n\
         ## R-12 — conditional\n\n**Valid:** conditional — until X\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        for id in ["R-10", "R-11", "R-12"] {
            deg.insert(deg_key(&p, id.to_string()), EXPOSURE_THRESHOLD + 10);
        }

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_cited_but_undeclared(&mut ds, &cat.conn, &deg)
                .unwrap()
                .is_empty(),
            "any declared class at all — invariant, dated, or conditional — takes an \
         entry out of this check's business"
        );
    }

    #[test]
    fn cited_but_undeclared_skips_an_archived_definer_located_under_archive_path() {
        let tmp = tempfile::tempdir().unwrap();
        let archive_dir = tmp.path().join("archive");
        let p = archive_dir.join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "led",
            &p,
            "## R-64 — archived by path, no class\n\nprose only\n",
        );

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-64"), EXPOSURE_THRESHOLD + 3);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        assert!(
            scan_cited_but_undeclared(&mut ds, &cat.conn, &deg)
                .unwrap()
                .is_empty(),
            "a definer located under an /archive/ path segment must not be reported \
         even though its exposure clears the gate"
        );
    }

    #[test]
    fn cited_but_undeclared_reports_only_the_active_twin_when_a_token_has_an_archived_definer() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let active = tmp.path().join("active.md");
        let archived = tmp.path().join("archived.md");
        seed_ledger(
            &cat,
            "active",
            &active,
            "## R-65 — active twin\n\nno class\n",
        );
        std::fs::write(&archived, "## R-65 — archived twin\n\nno class\n").unwrap();
        let row = TestArtifactRowBuilder::new("archived")
            .with_abs_path(&archived)
            .with_status("archived")
            .build();
        art_upsert(&cat, &row).unwrap();

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&active, "R-65"), EXPOSURE_THRESHOLD + 3);

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_cited_but_undeclared(&mut ds, &cat.conn, &deg).unwrap();
        assert_eq!(
            v.len(),
            1,
            "R-65 is defined in both an active and an archived file; only the active \
         one may be reported: {v:#?}"
        );
        assert_eq!(v[0].artifact_id, Some("active".to_string()));
    }

    // ---- scan_cited_but_undeclared: project scoping (Fix 2, MF-1) ---------------------

    #[test]
    fn cited_but_undeclared_reports_a_row_under_the_active_project_root() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        let p = root.join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(&cat, "led", &p, "## R-70 — in scope\n\nno class\n");

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-70"), EXPOSURE_THRESHOLD + 3);

        let ctx = ctx_rooted_at(cat, &root);
        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let v = {
            let cat = ctx.catalog.lock();
            scan_cited_but_undeclared(&mut ds, &cat.conn, &deg).unwrap()
        };
        assert_eq!(
            v.len(),
            1,
            "a row under the project root must be reported: {v:#?}"
        );
        let scoped_out = ds
            .scoped_out()
            .get("entry_cited_from_outside_but_undeclared")
            .cloned()
            .unwrap_or_default();
        assert!(
            scoped_out.is_empty(),
            "nothing was scoped out: {scoped_out:?}"
        );
    }

    #[test]
    fn cited_but_undeclared_does_not_report_a_row_under_a_sibling_root() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling_root).unwrap();
        let p = sibling_root.join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(&cat, "led", &p, "## R-71 — out of scope\n\nno class\n");

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-71"), EXPOSURE_THRESHOLD + 3);

        let ctx = ctx_rooted_at(cat, &active_root);
        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let v = {
            let cat = ctx.catalog.lock();
            scan_cited_but_undeclared(&mut ds, &cat.conn, &deg).unwrap()
        };
        assert!(
            v.is_empty(),
            "a row under a SIBLING root must not be reported when an active project is \
         set — component-boundary matching, not a prefix match: {v:#?}"
        );
        let scoped_out = ds
            .scoped_out()
            .get("entry_cited_from_outside_but_undeclared")
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            scoped_out.values().sum::<usize>(),
            1,
            "the scoped-out row must be COUNTED, not silently dropped — a filtered row \
         never becomes a Violation, so summary.total cannot count it, but this map \
         must: {scoped_out:?}"
        );
    }

    #[test]
    fn cited_but_undeclared_does_not_treat_a_prefix_matching_sibling_as_contained() {
        // `containing_root`'s own doc comment: "/proj/sub must not be treated as
        // contained by /proj/subterfuge". A `String::starts_with`-based scope check
        // would wrongly treat `active-project-2` as inside `active-project`, because
        // the STRING `.../active-project-2/...` starts with the string
        // `.../active-project` even though the directory is a sibling, not a child.
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let lookalike_root = tmp.path().join("active-project-2");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&lookalike_root).unwrap();
        let p = lookalike_root.join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(&cat, "led", &p, "## R-74 — prefix lookalike\n\nno class\n");

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-74"), EXPOSURE_THRESHOLD + 3);

        let ctx = ctx_rooted_at(cat, &active_root);
        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let v = {
            let cat = ctx.catalog.lock();
            scan_cited_but_undeclared(&mut ds, &cat.conn, &deg).unwrap()
        };
        assert!(
            v.is_empty(),
            "a string-prefix-matching sibling must not be treated as contained — \
         component-boundary matching, not String::starts_with: {v:#?}"
        );
        let scoped_out = ds
            .scoped_out()
            .get("entry_cited_from_outside_but_undeclared")
            .cloned()
            .unwrap_or_default();
        assert_eq!(scoped_out.values().sum::<usize>(), 1, "{scoped_out:?}");
    }

    #[test]
    fn cited_but_undeclared_reports_everything_when_there_is_no_active_project() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("led.md");
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(&cat, "led", &p, "## R-72 — no active project\n\nno class\n");

        let mut deg = std::collections::BTreeMap::new();
        deg.insert(deg_key(&p, "R-72"), EXPOSURE_THRESHOLD + 3);

        // `Scope::All`, deliberately, not `Scope::Project` — this IS the real "no active
        // project" arm in production, not a stand-in for it. `call()` never constructs a
        // `DoctorScope` with `Scope::Project` and no active project: `resolve_scope`
        // (`src/librarian/tools/scope.rs`) rewrites the `Scope::Project`/`Scope::Repo`,
        // no-active-project case to `(Scope::All, true)` *before* `DoctorScope::new` runs,
        // and `DoctorScope::new`
        // itself refuses that combination outright — `apply_scope`'s `require()` guard
        // errors on `Scope::Project` with no active project rather than degrading to empty
        // roots. Verified 2026-09-09 (correcting round-3 review Important 2, whose proposed
        // fix — routing this test through `Scope::Project` + `unscoped_ctx()` — panics on
        // `.unwrap()`: `scope::tests::scope_project_without_an_active_project_is_refused`
        // reproduces the same panic and is kept, inverted, as the test of THAT fact). So
        // `Scope::All` is not a weaker stand-in for "no active project" here; it is the only
        // state `DoctorScope` can ever actually be in when there is no active project.
        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_cited_but_undeclared(&mut ds, &cat.conn, &deg).unwrap();
        assert_eq!(
            v.len(),
            1,
            "no active project must mean NO scoping — report everything, not an empty \
         worklist, matching how call() degrades detect_move_candidates: {v:#?}"
        );
        let scoped_out = ds
            .scoped_out()
            .get("entry_cited_from_outside_but_undeclared")
            .cloned()
            .unwrap_or_default();
        assert!(scoped_out.is_empty(), "{scoped_out:?}");
    }

    #[tokio::test]
    async fn call_wires_a_live_entry_indegree_into_scan_cited_but_undeclared() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let led = tmp.path().join("led.md");
        seed_ledger(&cat, "led", &led, "## R-1 — undeclared\n\nno class here\n");
        // EXPOSURE_THRESHOLD distinct citing files, each a unique definer-free citer, so
        // entry_indegree's real, computed-from-disk value clears the gate.
        for i in 0..EXPOSURE_THRESHOLD {
            let p = tmp.path().join(format!("citer-{i}.md"));
            seed_ledger(&cat, &format!("citer-{i}"), &p, "see R-1\n");
        }

        let ctx = checkout_ctx(cat, tmp.path());
        let out = call(&ctx, json!({})).await.unwrap();

        assert_eq!(
            out["summary"]["by_check"]["entry_cited_from_outside_but_undeclared"],
            json!(1),
            "call() must wire a REAL entry_indegree into scan_cited_but_undeclared, not \
             an empty/placeholder map: {out:#?}"
        );
    }

    #[tokio::test]
    async fn call_reports_slug_coverage_in_catalog_health() {
        // Reported unconditionally, not gated on a threshold: every row without a slug
        // is a source that cannot carry an entry-grain citation, and the number is how
        // anyone knows the Layer 3a backfill has not run.
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let led = tmp.path().join("led.md");
        seed_ledger(&cat, "led", &led, "## R-1 — a\n\nbody\n");

        let ctx = checkout_ctx(cat, tmp.path());
        let out = call(&ctx, json!({})).await.unwrap();

        assert_eq!(
            out["catalog_health"]["slug_coverage"]["without_slug"],
            json!(1),
            "the seeded artifact has no slug and must be counted: {out:#?}"
        );
        assert_eq!(
            out["catalog_health"]["slug_coverage"]["with_slug"],
            json!(0)
        );
    }

    #[tokio::test]
    async fn export_augmentations_writes_a_sidecar_stamps_the_declaration_and_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        // Augmented, and declaring nothing yet — the state every augmented artifact was in
        // before this fix existed.
        seed_declared(&cat, root, "t", None, true);
        let ctx = TestToolContextBuilder::new(cat).build();

        let sidecar = root.join("docs/augmentations/t.yaml");
        let args = || json!({ "fix": "export_augmentations", "root": root.to_string_lossy() });

        let dry = call(&ctx, args()).await.unwrap();
        assert_eq!(dry["mode"], json!("dry_run"));
        assert_eq!(dry["totals"]["exported"], json!(1), "{dry:#?}");
        assert!(
            !sidecar.exists(),
            "a dry run must write nothing — this fix's whole value is that it runs on a \
             machine holding the only copy of these rows"
        );

        let mut applied = args();
        applied["confirm"] = json!(true);
        let out = call(&ctx, applied.clone()).await.unwrap();
        assert_eq!(out["mode"], json!("applied"));
        assert_eq!(out["totals"]["exported"], json!(1), "{out:#?}");
        assert_eq!(out["totals"]["failed"], json!(0), "{out:#?}");

        let doc = crate::librarian::augmentation_sidecar::read(&sidecar)
            .expect("the sidecar must be written and parseable");
        assert_eq!(doc.prompt, "p");

        // The sidecar alone is inert: nothing finds it unless the artifact names it.
        let content = std::fs::read_to_string(root.join("t.md")).unwrap();
        assert!(
            content.contains("expects_augmentation: docs/augmentations/t.yaml"),
            "the declaration must be stamped, or reindex has no way to reach the file it \
             just wrote: {content}"
        );

        // Idempotent: a second confirmed run must not rewrite files it already exported.
        let again = call(&ctx, applied).await.unwrap();
        assert_eq!(
            again["totals"]["exported"],
            json!(0),
            "already-exported artifacts must be skipped, not rewritten: {again:#?}"
        );
    }

    /// An artifact the export DECLINES to touch must be reported, never silently omitted.
    ///
    /// The idempotence asserted by the test above is correct and worth keeping — but it
    /// is delivered by a bare `continue`, so the only trace of a decision not to act is
    /// a `0` in a count of what was written. `exported: 0` is a truthful answer to "how
    /// many did you create?" and the wrong answer to "did you fix my drift?", which is
    /// what the caller actually asked. There is no error, no refusal, and no mention of
    /// the artifact.
    ///
    /// That silence is what turns a wrong remedy into an invisible one:
    /// `sidecar_shape_drift` prescribes this very fix for a case whose sidecar exists by
    /// the check's own precondition, and the reader gets a clean exit and no repair.
    /// Making the skip legible is the mechanism half of that bug — it reports the
    /// no-op whether or not anyone suspected one.
    #[tokio::test]
    async fn an_already_exported_artifact_is_reported_as_skipped_not_silently_omitted() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_declared(&cat, root, "t", None, true);
        let ctx = TestToolContextBuilder::new(cat).build();

        let args = json!({
            "fix": "export_augmentations",
            "root": root.to_string_lossy(),
            "confirm": true,
        });

        let first = call(&ctx, args.clone()).await.unwrap();
        assert_eq!(first["totals"]["exported"], json!(1), "{first:#?}");
        assert_eq!(
            first["totals"]["skipped"],
            json!(0),
            "nothing is already-exported on the first run: {first:#?}"
        );

        let second = call(&ctx, args).await.unwrap();
        assert_eq!(second["totals"]["exported"], json!(0), "{second:#?}");
        assert_eq!(
            second["totals"]["skipped"],
            json!(1),
            "a run that wrote nothing BECAUSE everything was already exported must say \
                 so; `exported: 0` alone is indistinguishable from `nothing matched`: \
                 {second:#?}"
        );
        assert_eq!(
            second["skipped"][0]["path"]
                .as_str()
                .map(|p| p.ends_with("t.md")),
            Some(true),
            "and it must name WHICH artifact it declined to touch, or the reader \
                 cannot tell whether their artifact was the one skipped: {second:#?}"
        );
    }

    /// `docs/a-b.md` and `docs/a/b.md` map to one sidecar name, because `rel_path_for` joins path
    /// components with `-`. Writing both would leave the shape of whichever came last in a file two
    /// documents declare. The export gives the path to the first document (by path) and refuses the
    /// second by name, in a dry run too, and writes and stamps nothing for it.
    #[tokio::test]
    async fn export_augmentations_refuses_a_second_document_that_maps_to_the_same_sidecar() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_declared(&cat, root, "a-b", None, true);
        seed_declared(&cat, root, "a/b", None, true);
        let ctx = TestToolContextBuilder::new(cat).build();
        let args = json!({ "fix": "export_augmentations", "root": root.to_string_lossy() });

        let dry = call(&ctx, args.clone()).await.unwrap();
        assert_eq!(dry["totals"]["exported"], json!(1), "{dry:#?}");
        assert_eq!(dry["totals"]["failed"], json!(1), "{dry:#?}");

        let mut applied = args;
        applied["confirm"] = json!(true);
        let out = call(&ctx, applied).await.unwrap();
        assert_eq!(out["totals"]["exported"], json!(1), "{out:#?}");
        assert_eq!(out["totals"]["failed"], json!(1), "{out:#?}");
        let failed = out["failed"].to_string();
        assert!(
            failed.contains("a/b.md") && failed.contains("docs/augmentations/a-b.yaml"),
            "the refusal names the document and the shared sidecar: {failed}"
        );

        let first = std::fs::read_to_string(root.join("a-b.md")).unwrap();
        let second = std::fs::read_to_string(root.join("a/b.md")).unwrap();
        assert!(first.contains("expects_augmentation: docs/augmentations/a-b.yaml"));
        assert!(
            !second.contains("expects_augmentation"),
            "the refused document is not stamped with a sidecar it does not own: {second}"
        );
    }

    /// Seed `a-b.md` (augmented, undeclared) beside a sidecar already on disk at its default path,
    /// then run the confirmed export. Returns the result and the repo root guard.
    async fn export_over_an_existing_sidecar(
        existing: &str,
    ) -> (serde_json::Value, tempfile::TempDir) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::write(root.join("a/b.md"), "# another document\n").unwrap();
        std::fs::create_dir_all(root.join("docs/augmentations")).unwrap();
        std::fs::write(root.join("docs/augmentations/a-b.yaml"), existing).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_declared(&cat, root, "a-b", None, true);
        let ctx = TestToolContextBuilder::new(cat).build();
        let out = call(
            &ctx,
            json!({ "fix": "export_augmentations", "root": root.to_string_lossy(), "confirm": true }),
        )
        .await
        .unwrap();
        (out, tmp)
    }

    /// `a-b.md` and `a/b.md` map to one sidecar name. A sidecar already on disk that names `a/b.md`
    /// as its owner, while `a/b.md` still exists, is not `a-b.md`'s to replace: the export refuses,
    /// writes nothing and stamps nothing.
    #[tokio::test]
    async fn export_augmentations_refuses_a_sidecar_on_disk_that_names_another_existing_owner() {
        let (out, tmp) = export_over_an_existing_sidecar("prompt: THEIRS\nowner: a/b.md\n").await;
        let root = tmp.path();

        assert_eq!(out["totals"]["exported"], json!(0), "{out:#?}");
        assert_eq!(out["totals"]["failed"], json!(1), "{out:#?}");
        let failed = out["failed"].to_string();
        assert!(
            failed.contains("a/b.md") && failed.contains("docs/augmentations/a-b.yaml"),
            "the refusal names the owner and the sidecar: {failed}"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("docs/augmentations/a-b.yaml")).unwrap(),
            "prompt: THEIRS\nowner: a/b.md\n"
        );
        assert!(!std::fs::read_to_string(root.join("a-b.md"))
            .unwrap()
            .contains("expects_augmentation"));
    }

    /// The owner is a path, and a path outlives nothing: a document that moved leaves its old path
    /// empty. A sidecar whose owner is gone, or that never named one (written before the field
    /// existed), is the exporting document's to take; the rewrite records the new owner.
    #[tokio::test]
    async fn export_augmentations_takes_a_sidecar_whose_owner_is_gone_or_never_named() {
        for existing in ["prompt: OLD\nowner: moved-away.md\n", "prompt: OLD\n"] {
            let (out, tmp) = export_over_an_existing_sidecar(existing).await;

            assert_eq!(
                out["totals"]["exported"],
                json!(1),
                "{existing:?}: {out:#?}"
            );
            let written =
                std::fs::read_to_string(tmp.path().join("docs/augmentations/a-b.yaml")).unwrap();
            assert!(written.contains("owner: a-b.md"), "{existing:?}: {written}");
        }
    }

    /// A sidecar the export creates names its document, so the next writer that meets the file can
    /// tell whose it is.
    #[tokio::test]
    async fn export_augmentations_records_the_owner_in_a_new_sidecar() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_declared(&cat, root, "docs/note", None, true);
        let ctx = TestToolContextBuilder::new(cat).build();

        let out = call(
            &ctx,
            json!({ "fix": "export_augmentations", "root": root.to_string_lossy(), "confirm": true }),
        )
        .await
        .unwrap();

        assert_eq!(out["totals"]["exported"], json!(1), "{out:#?}");
        let written =
            std::fs::read_to_string(root.join("docs/augmentations/docs-note.yaml")).unwrap();
        assert!(written.contains("owner: docs/note.md"), "{written}");
    }

    /// This fix WRITES and the catalog is machine-global (a sweep with no scope once
    /// touched 207 files across five unrelated repos).
    #[tokio::test]
    async fn export_augmentations_refuses_without_a_scope() {
        let cat = Catalog::open_in_memory().unwrap();
        let ctx = TestToolContextBuilder::new(cat).build();
        let err = call(&ctx, json!({ "fix": "export_augmentations" }))
            .await
            .unwrap_err();
        let text = format!("{err:#}");
        assert!(
            text.contains("root="),
            "the refusal must name the way out: {text}"
        );
    }

    /// Seeds an augmented artifact that declares its sidecar, plus the sidecar itself holding
    /// `prompt`. Returns the sidecar's path. The catalog row's prompt is `seed_declared`'s
    /// `"p"`, so passing anything else here creates drift on exactly one field.
    ///
    /// FIXTURE NOTE — `.git` is load-bearing and no assertion can say so.
    /// `scan_sidecar_shape_drift` resolves the sidecar through the artifact's git root; with
    /// no `.git` the scan skips every artifact and returns empty, so the silence tests below
    /// would pass for the wrong reason and the drift test would fail confusingly. If this line
    /// is ever removed as tidy-up, two of the four tests stop discriminating while still
    /// passing.
    fn seed_with_sidecar(
        cat: &Catalog,
        root: &std::path::Path,
        name: &str,
        prompt: &str,
    ) -> std::path::PathBuf {
        use crate::librarian::augmentation_sidecar as sc;
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let art = root.join(format!("{name}.md"));
        let rel = sc::rel_path_for(root, &art);
        seed_declared(cat, root, name, Some(&rel), true);
        let path = root.join(&rel);
        sc::write(
            &path,
            &sc::AugmentationSidecar {
                schema_version: sc::SCHEMA_VERSION,
                prompt: prompt.to_string(),
                entry_collection: None,
                params_schema: None,
                append_mode: false,
                history_cap: None,
                owner: None,
            },
        )
        .unwrap();
        path
    }

    /// The safety net for `doc(action="augment")`'s write-through, which can only ever cover the
    /// call sites someone remembered to sweep.
    ///
    /// PAIRING NOTE — this test and `..._is_silent_when_the_two_agree` are monotone in
    /// OPPOSITE directions, and that is the whole reason the pair is coverage rather than
    /// decoration. This one asserts a violation IS produced, which is monotone under
    /// over-reporting: a check that flagged every augmented artifact would pass it. Its
    /// sibling asserts silence when they agree, which is monotone under the check being dead.
    /// Either alone leaves a direction unguarded. See reconnaissance-patterns R-132.
    #[test]
    fn sidecar_shape_drift_reports_the_fields_that_disagree() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_with_sidecar(&cat, tmp.path(), "t", "the superseded prompt");

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_sidecar_shape_drift(&cat.conn, &mut ds).unwrap();

        assert_eq!(v.len(), 1, "exactly the drifted artifact must fire: {v:#?}");
        assert_eq!(v[0].check, "sidecar_shape_drift");
        assert!(
            v[0].detail.contains("prompt"),
            "the detail must NAME the drifting field — a reader cannot act on \"they differ\": {}",
            v[0].detail
        );
        assert!(
            v[0].detail.contains("CANNOT TELL WHICH"),
            "the detail must refuse to guess the direction; prescribing a re-export blindly \
             would overwrite a pulled shape with a stale local row: {}",
            v[0].detail
        );
    }

    /// The other direction of the pair above.
    #[test]
    fn sidecar_shape_drift_is_silent_when_the_two_agree() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        // "p" is exactly what `seed_declared` puts in the catalog row.
        seed_with_sidecar(&cat, tmp.path(), "t", "p");

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_sidecar_shape_drift(&cat.conn, &mut ds).unwrap();

        assert!(v.is_empty(), "an in-sync pair must not fire: {v:#?}");
    }

    /// Comparison is STRUCTURAL, never byte-wise. A real committed sidecar in this repo was
    /// hand-edited (`2a8decc5`) because nothing could refresh it, so byte comparison would
    /// have fired on a file that says exactly the right thing — and a check that cries wolf on
    /// correct files trains its readers to skip it.
    #[test]
    fn a_hand_formatted_sidecar_saying_the_same_thing_is_not_drift() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let path = seed_with_sidecar(&cat, tmp.path(), "t", "p");

        // A YAML comment no serializer emits: byte-different, semantically identical.
        let hand = std::fs::read_to_string(&path).unwrap() + "# hand-edited, and still correct\n";
        std::fs::write(&path, &hand).unwrap();

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_sidecar_shape_drift(&cat.conn, &mut ds).unwrap();

        assert!(
            v.is_empty(),
            "a byte-different but semantically identical sidecar must not fire: {v:#?}"
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            hand,
            "and a read-only scan must not rewrite the file it inspected"
        );
    }

    /// Reported separately because a checkout that has not opted in never reads a committed sidecar: a corrupt committed shape sits unread until the machine holding
    /// the row loses it — the one moment it is needed. R-133: an alarm on a path nobody walks.
    #[test]
    fn a_corrupt_sidecar_is_reported_rather_than_read_as_agreement() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let path = seed_with_sidecar(&cat, tmp.path(), "t", "p");
        std::fs::write(&path, "prompt: [unterminated\n\t\tnonsense: {{{\n").unwrap();

        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_sidecar_shape_drift(&cat.conn, &mut ds).unwrap();

        assert_eq!(v.len(), 1, "the corrupt sidecar must fire: {v:#?}");
        assert_eq!(
            v[0].check, "sidecar_unparseable",
            "a corrupt sidecar is a different finding from drift, and needs different advice"
        );
    }

    /// The READ side of `expects_augmentation:`. The declared string is the document's own text,
    /// extension-gated only, so `sidecar_shape_drift` opened `../secret.yaml` or an absolute path
    /// and `serde_yml`'s error echoed the value it could not parse (`invalid type: string
    /// "ghp_…"`), which reached the agent verbatim in `sidecar_unparseable`'s detail.
    ///
    /// The control is the first assertion: reading the file directly DOES echo the token, so a
    /// green result below is the containment's doing and not a parser that never echoes.
    #[test]
    fn a_sidecar_declared_outside_the_repo_is_refused_and_its_content_never_echoed() {
        use crate::librarian::augmentation_sidecar as sc;
        const TOKEN: &str = "ghp_FAKE_TOKEN_DO_NOT_ECHO";
        let base = tempfile::tempdir().unwrap();
        let repo = base.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        let secret = base.path().join("secret.yaml");
        std::fs::write(&secret, format!("{TOKEN}\n")).unwrap();
        let direct = format!("{:#}", sc::read(&secret).unwrap_err());
        assert!(
            direct.contains(TOKEN),
            "control: the parser echoes it: {direct}"
        );

        for decl in [
            "../secret.yaml".to_string(),
            secret.to_string_lossy().to_string(),
        ] {
            let cat = Catalog::open_in_memory().unwrap();
            seed_declared(&cat, &repo, "t", Some(&decl), true);
            assert!(
                repo.join(&decl).is_file(),
                "precondition: `{decl}` resolves to the file"
            );
            let mut ds = scope::DoctorScope::new(
                super::super::scope::Scope::All,
                &unscoped_ctx(),
                &unscoped_conn(),
            )
            .unwrap();

            let v = scan_sidecar_shape_drift(&cat.conn, &mut ds).unwrap();

            let rendered = format!("{v:#?}");
            assert!(
                !rendered.contains(TOKEN),
                "`{decl}` leaked file content: {rendered}"
            );
            assert_eq!(v.len(), 1, "the refusal is itself a finding: {rendered}");
            assert!(
                rendered.contains("an absolute path or a `..` segment"),
                "the LEXICAL refusal, not just any containment message: {rendered}"
            );
        }
    }

    /// Same refusal for a declared path that passes through a symlinked directory.
    #[cfg(unix)]
    #[test]
    fn a_sidecar_behind_a_directory_link_out_of_the_repo_is_refused_and_never_echoed() {
        const TOKEN: &str = "ghp_FAKE_TOKEN_DO_NOT_ECHO";
        let base = tempfile::tempdir().unwrap();
        let repo = base.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("docs")).unwrap();
        let outside = base.path().join("elsewhere");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("t.yaml"), format!("{TOKEN}\n")).unwrap();
        std::os::unix::fs::symlink(&outside, repo.join("docs/augmentations")).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_declared(&cat, &repo, "t", Some("docs/augmentations/t.yaml"), true);
        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();

        let v = scan_sidecar_shape_drift(&cat.conn, &mut ds).unwrap();

        let rendered = format!("{v:#?}");
        assert!(!rendered.contains(TOKEN), "leaked file content: {rendered}");
        assert_eq!(v.len(), 1, "{rendered}");
        assert!(
            rendered.contains("outside the repository root"),
            "{rendered}"
        );
    }

    /// LOW 3: a read-side REFUSAL is not a parse failure. `sidecar_unparseable` carried the remedy
    /// "Repair the YAML by hand, or delete it", which for a directory link targets a file OUTSIDE
    /// the repository. And `augmentation_declared_but_absent` checked `root.join(rel).is_file()`
    /// unconfined, so it called an outside sidecar "present" and said "Run reindex", which now
    /// refuses.
    #[cfg(unix)]
    #[test]
    fn a_refused_sidecar_is_not_advised_as_a_file_to_repair_or_to_reindex() {
        let base = tempfile::tempdir().unwrap();
        let repo = base.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("docs")).unwrap();
        let outside = base.path().join("elsewhere");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("t.yaml"), "prompt: x\n").unwrap();
        std::os::unix::fs::symlink(&outside, repo.join("docs/augmentations")).unwrap();

        // Declared, with a row: the read-side scan.
        let cat = Catalog::open_in_memory().unwrap();
        seed_declared(&cat, &repo, "t", Some("docs/augmentations/t.yaml"), true);
        let mut ds = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let v = scan_sidecar_shape_drift(&cat.conn, &mut ds).unwrap();
        assert_eq!(v.len(), 1, "{v:#?}");
        let detail = &v[0].detail;
        assert!(
            !detail.contains("Repair the YAML") && !detail.contains("delete it"),
            "the remedy for a REFUSED path must not point at the file behind the link: {detail}"
        );
        assert!(detail.contains("outside the repository root"), "{detail}");

        // Declared, no row: the declared-but-absent scan.
        let cat2 = Catalog::open_in_memory().unwrap();
        seed_declared(&cat2, &repo, "u", Some("docs/augmentations/t.yaml"), false);
        let mut ds2 = scope::DoctorScope::new(
            super::super::scope::Scope::All,
            &unscoped_ctx(),
            &unscoped_conn(),
        )
        .unwrap();
        let all = scan_augmentation_declared_but_absent(&mut ds2, &cat2.conn).unwrap();
        let d = &all
            .iter()
            .find(|x| x.artifact_id.as_deref() == Some("u"))
            .expect("the declaration is still a finding")
            .detail;
        assert!(
            !d.contains("Run librarian(action=\"reindex\")"),
            "reindex refuses an outside sidecar, so it must not be the advice: {d}"
        );
        assert!(d.contains("outside the repository root"), "{d}");
    }

    /// `fix` has one value, `export_augmentations`. Every other value is refused in one error that
    /// names the value given and the one accepted (the error is where a caller learns the
    /// vocabulary), and names no other repair; the schema's `fix` enum lists it alone; and
    /// `export_augmentations` itself still runs.
    // mutation: accept `prune_missing` again (its dry run answers), or list a second value in the
    // schema enum.
    #[tokio::test]
    async fn doctor_fix_accepts_only_export_augmentations() {
        use crate::librarian::tools::Tool as _;

        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_string_lossy().to_string();
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build();
        let refused = [
            "prune_missing",
            "rehome",
            "repair_frontmatter_id",
            "mint_slugs",
            "nonsense",
        ];
        for fix in refused {
            let err = call(
                &ctx,
                json!({ "fix": fix, "root": "/gone/repo", "old_root": "/gone/repo", "new_root": root }),
            )
            .await
            .expect_err(fix);
            let text = format!("{err:#}");
            assert!(
                text.contains(&format!("'{fix}'")) && text.contains("export_augmentations"),
                "{fix}: the refusal names the value and the one accepted: {text}"
            );
            for other in refused.iter().filter(|other| **other != fix) {
                assert!(!text.contains(other), "{fix}: names `{other}`: {text}");
            }
        }

        let out = call(&ctx, json!({ "fix": "export_augmentations", "root": root }))
            .await
            .expect("export_augmentations runs");
        assert_eq!(out["fix"], "export_augmentations", "{out}");
        assert_eq!(out["mode"], "dry_run", "{out}");

        let schema = crate::librarian::tools::librarian::Librarian.input_schema();
        assert_eq!(
            schema["properties"]["fix"]["enum"],
            json!(["export_augmentations"]),
            "{}",
            schema["properties"]["fix"]
        );
    }

    #[tokio::test]
    async fn call_reports_entry_validity_scoped_out_rows_in_catalog_health() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling_root).unwrap();
        let cat = Catalog::open_in_memory().unwrap();

        // The undeclared, above-threshold entry lives OUTSIDE the active project.
        let led = sibling_root.join("led.md");
        seed_ledger(&cat, "led", &led, "## R-73 — outside\n\nno class here\n");
        for i in 0..EXPOSURE_THRESHOLD {
            let p = sibling_root.join(format!("citer-{i}.md"));
            seed_ledger(&cat, &format!("citer-{i}"), &p, "see R-73\n");
        }

        let ctx = checkout_ctx(cat, &active_root);
        let out = call(&ctx, json!({})).await.unwrap();

        // Asserted as `0`, not as an absent key. This test used to read
        // absence as "the check found nothing here" — which was the OB-5
        // ambiguity being load-bearing inside the suite itself, since
        // absence equally meant "the check never ran". `by_check` is now
        // seeded with every declared check at 0, so the intent is stated
        // directly and the assertion is strictly sharper: it distinguishes
        // ran-and-found-nothing from a check that is not there at all,
        // which `is_none()` could not.
        assert_eq!(
            out["summary"]["by_check"]["entry_cited_from_outside_but_undeclared"].as_u64(),
            Some(0),
            "the scoped-out row must not be COUNTED for the active project: {out:#?}"
        );
        assert!(
            out["catalog_health"]["entry_validity_scoped_by_project"]
                .as_object()
                .is_some_and(|m| !m.is_empty()),
            "the drop must be ANNOUNCED, not silent — same discipline as \
             outside_roots_by_project: {out:#?}"
        );
        assert!(
            out["catalog_health"]["hint"]
                .as_str()
                .unwrap()
                .contains("scoped out"),
            "{out:#?}"
        );
    }

    #[tokio::test]
    async fn call_accumulates_scoped_out_counts_per_root_across_checks_and_keeps_roots_distinct() {
        // Fix Round 2, M7 + M10, composed per the brief: M7 is the call()-level fold
        // `+= n` vs `= n` merging conditional_scoped/dated_scoped/cited_scoped — that
        // only diverges when TWO DIFFERENT checks contribute to the SAME group key,
        // since a single check's own scoped_out map already pre-accumulates same-key
        // rows before this fold ever sees them. M10 is the group key itself collapsing
        // to a constant. Root A gets a conditional AND a dated contribution (pins M7's
        // accumulation); root B gets an unrelated cited-but-undeclared contribution
        // under a DIFFERENT root (pins M10's per-root distinctness).
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_a = tmp.path().join("sibling-a");
        let sibling_b = tmp.path().join("sibling-b");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling_a).unwrap();
        std::fs::create_dir_all(&sibling_b).unwrap();
        let cat = Catalog::open_in_memory().unwrap();

        let cond_a = sibling_a.join("cond.md");
        seed_ledger(
            &cat,
            "cond-a",
            &cond_a,
            "## RA-1 — conditional\n\n**Valid:** conditional — until X\n",
        );
        let dated_a = sibling_a.join("dated.md");
        seed_ledger(
            &cat,
            "dated-a",
            &dated_a,
            "## RA-2 — dated\n\n**Valid:** dated 2020-01-01\n",
        );
        let cited_b = sibling_b.join("cited.md");
        seed_ledger(
            &cat,
            "cited-b",
            &cited_b,
            "## RB-1 — undeclared\n\nno class\n",
        );

        // EXPOSURE_THRESHOLD real citers per entry — call() computes indegree from the
        // real corpus, unlike the lower-level scan_* tests above which hand-build it.
        for (idx, id) in ["RA-1", "RA-2", "RB-1"].into_iter().enumerate() {
            for i in 0..EXPOSURE_THRESHOLD {
                let p = tmp.path().join(format!("citer-{idx}-{i}.md"));
                seed_ledger(
                    &cat,
                    &format!("citer-{idx}-{i}"),
                    &p,
                    &format!("see {id}\n"),
                );
            }
        }

        let ctx = checkout_ctx(cat, &active_root);
        let out = call(&ctx, json!({})).await.unwrap();

        let scoped = out["catalog_health"]["entry_validity_scoped_by_project"]
            .as_object()
            .unwrap_or_else(|| panic!("scoped-out rows must be announced: {out:#?}"));
        // Forward-slash, like `deg_key` and for the same reason: `outside_roots_group`
        // keys this map on the catalog's `abs_path` spelling, so a native lookup key
        // misses on Windows.
        let root_a_key = crate::util::fs::RepoPath::from_path(&sibling_a).into_string();
        let root_b_key = crate::util::fs::RepoPath::from_path(&sibling_b).into_string();
        assert_eq!(
            scoped.len(),
            2,
            "exactly two distinct project roots, not one collapsed bucket: {scoped:#?}"
        );
        assert_eq!(
            scoped.get(&root_a_key),
            Some(&json!(2)),
            "root A gets contributions from TWO DIFFERENT checks (conditional + dated) — \
             the call()-level fold must ACCUMULATE them, not overwrite: {scoped:#?}"
        );
        assert_eq!(
            scoped.get(&root_b_key),
            Some(&json!(1)),
            "root B must be its OWN key, not merged into root A's: {scoped:#?}"
        );
    }

    #[test]
    fn duplicate_definitions_finds_a_token_defined_twice() {
        let body = "# L\n\n## R-147 — first\n\ntext\n\n## R-147 — second\n";
        let got = duplicate_definitions(body, &["R".to_string()]);
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].0, "R-147");
        assert_eq!(
            got[0].1,
            vec![3, 7],
            "1-indexed defining lines, not a constant/level/0-indexed stand-in: {got:?}"
        );
    }

    /// The negative direction. Without it the function could return every token
    /// it sees and still pass the test above — an existence assertion is monotone
    /// under widening.
    #[test]
    fn duplicate_definitions_is_silent_on_a_clean_ledger() {
        let body = "# L\n\n## R-147 — first\n\n## R-148 — second\n";
        assert!(duplicate_definitions(body, &["R".to_string()]).is_empty());
    }

    /// A `### A-28` sub-heading NESTED inside its own `## A-28` entry is not a
    /// second definition — it is the shape every ledger in this repo that grew
    /// past a one-line entry actually uses (`docs/trackers/prompt-hamsa-audit-log.md`
    /// nests five `### A-28` sub-headings under one `## A-28`). LOAD-BEARING
    /// DETAIL: the `###` is strictly DEEPER than the `##` AND its line falls
    /// inside the `##` entry's span (before the next `##`-or-shallower heading)
    /// — flatten either half (make it `## A-28` again, or move it past the next
    /// `##` sibling) and this becomes a real duplicate, which the paired test
    /// below confirms still fires.
    #[test]
    fn duplicate_definitions_is_silent_on_a_nested_sub_heading_of_the_same_token() {
        let body = "# L\n\n## A-28 — x\n\nprose\n\n### A-28 — sub\n\nmore prose\n";
        assert!(
            duplicate_definitions(body, &["A".to_string()]).is_empty(),
            "a sub-heading documenting its own entry must not count as a redefinition"
        );
    }

    /// The paired positive: two definitions at the SAME level are never "nested",
    /// however close their lines are, so the filter added for the test above must
    /// not swallow this — the shape a real cross-host merge actually produces,
    /// since both clones allocate from the ledger's existing heading level
    /// (`body_entry_heading_level`, `src/librarian/text/entry_section.rs`).
    ///
    /// LOAD-BEARING, AND WEAKER THAN IT LOOKS — annotated so nobody credits it with
    /// coverage it does not provide. The fixture is three headings: `##` at line 3, a
    /// nested `###` at line 5, `##` at line 7. The assertion names the surviving lines
    /// instead of counting them, which is strictly stronger and free.
    ///
    /// It is NOT, however, closing a hole, and the mutation run that established this
    /// corrected the reason it was written (2026-09-02). The count form it replaced,
    /// `got[0].1.len() == 2`, was adequate here: the level check is what protects line
    /// 7, and keeping or dropping line 5 moves the length to 3 or 2 — so on this
    /// fixture every mutation that changes WHICH lines survive also changes HOW MANY.
    /// Five were tried (`>` to `>=` on the level check, sort by level, sort by level
    /// descending, widening `end_line`, pushing spans unconditionally) and none
    /// produced two WRONG survivors. The one that did — reversing the sort — is
    /// already killed by `duplicate_definitions_finds_a_token_defined_twice`.
    ///
    /// Do not weaken this back to a count; do not cite it as evidence that a count
    /// form is unsafe here. That claim was checked and did not hold.
    #[test]
    fn duplicate_definitions_still_fires_on_a_same_level_duplicate_beside_a_nested_one() {
        let body = "# L\n\n## A-28 — x\n\n### A-28 — sub\n\n## A-28 — y\n";
        let got = duplicate_definitions(body, &["A".to_string()]);
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].0, "A-28");
        assert_eq!(
            got[0].1,
            vec![3, 7],
            "1-indexed surviving lines — the nested ### at 5 dropped, the two ## at 3 \
             and 7 kept: {got:?}"
        );
    }

    /// A prefix the ledger does not declare is not this ledger's namespace.
    #[test]
    fn duplicate_definitions_ignores_an_undeclared_prefix() {
        let body = "# L\n\n## T-1 — a\n\n## T-1 — b\n";
        assert!(duplicate_definitions(body, &["R".to_string()]).is_empty());
    }

    /// `## A-9 Addendum` has no dash separator, so it defines nothing —
    /// two of them are two sections ABOUT A-9, not a duplicate definition.
    #[test]
    fn duplicate_definitions_needs_the_dash_separator() {
        let body = "# L\n\n## R-9 Addendum\n\n## R-9 Addendum\n";
        assert!(duplicate_definitions(body, &["R".to_string()]).is_empty());
    }

    /// `entry_sections` excludes headings inside YAML frontmatter — a heading-shaped
    /// line there is a comment, not a definition (`entry_sections_do_not_define_a_heading_shaped_line_inside_frontmatter`
    /// pins the same fact one layer down). Building on `entry_sections` rather than
    /// raw `headings::parse` is what makes this hold; a version built on
    /// `headings::parse` plus a local regex would report a false duplicate here.
    #[test]
    fn duplicate_definitions_ignores_a_heading_shaped_line_inside_frontmatter() {
        let body = "\
---
kind: tracker
## R-1 — hidden inside frontmatter, must not define
entry_prefix: R
---
## R-1 — real
body
";
        assert!(
            duplicate_definitions(body, &["R".to_string()]).is_empty(),
            "the frontmatter comment must not count as a second definition"
        );
    }

    /// Params-ledger gap: a ledger whose body is an index TABLE (no `## R-N` headings)
    /// that carries `| R-7 |` twice. `duplicate_definitions` sees no `EntrySection`
    /// there, so this surface was uncovered
    /// (`docs/issues/2026-09-24-residual-params-ledger-cross-host-high-water.md`).
    #[test]
    fn duplicate_index_rows_finds_a_row_token_listed_twice() {
        let body = "# L\n\n| ID | t |\n|---|---|\n| R-7 | a |\n| R-8 | b |\n| `R-7` | c |\n";
        let got = duplicate_index_rows(body, &["R".to_string()]);
        assert_eq!(got, vec![("R-7".to_string(), vec![5, 7])], "{got:?}");
    }

    /// Negative direction, and the false-positive boundary: a heading plus its own
    /// index row is the documented prose flow, a prefix the ledger does not declare is
    /// not its namespace, prose/frontmatter/fenced mentions are not rows, and `R-1`
    /// must not match `R-12`.
    #[test]
    fn duplicate_index_rows_is_silent_on_the_legitimate_shapes() {
        let p = ["R".to_string()];
        let heading_and_row = "# L\n\n| R-1 | a |\n\n## R-1 — a\n";
        assert!(duplicate_index_rows(heading_and_row, &p).is_empty());
        let undeclared = "| T-1 | a |\n| T-1 | b |\n";
        assert!(duplicate_index_rows(undeclared, &p).is_empty());
        let prose = "| R-1 | a |\n\nsee | R-1 | inline and R-1 again\n";
        assert!(duplicate_index_rows(prose, &p).is_empty());
        let prefix_boundary = "| R-1 | a |\n| R-12 | b |\n";
        assert!(duplicate_index_rows(prefix_boundary, &p).is_empty());
        let frontmatter = "---\n| R-1 | a |\nentry_prefix: R\n---\n| R-1 | a |\n";
        assert!(duplicate_index_rows(frontmatter, &p).is_empty());
        let two_tables = "| R-1 | a |\n\ntext\n\n| R-1 | b |\n";
        assert!(duplicate_index_rows(two_tables, &p).is_empty());
        let fenced = "| R-1 | a |\n```\n| R-1 | a |\n```\n";
        assert!(duplicate_index_rows(fenced, &p).is_empty());
    }

    /// Wired end to end: the doctor reports the table-row duplicate under the same
    /// `entry_defined_twice` check, naming the lines.
    #[tokio::test]
    async fn entry_defined_twice_fires_on_a_duplicated_index_row() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("active-project");
        let cat = Catalog::open_in_memory().unwrap();
        let body = "---\nentry_prefix: R\n---\n\n| ID | t |\n| R-7 | a |\n| R-7 | b |\n";
        seed_ledger(&cat, "bbbbbbbbbbbbbbbb", &root.join("docs/ledger.md"), body);
        let ctx = checkout_ctx(cat, &root);
        let out = call(&ctx, json!({})).await.unwrap();
        let found = violations_named(&out, "entry_defined_twice");
        assert_eq!(found.len(), 1, "{out:#?}");
        let detail = found[0]["detail"].as_str().unwrap();
        assert!(
            detail.contains("R-7") && detail.contains("at lines 6, 7"),
            "{detail}"
        );
    }

    /// Two distinct duplicated tokens, sorted by token in the result — the brief's
    /// explicit ordering contract. Without a second token, `.take(1)` after the
    /// filter (or any other single-result shortcut) would still pass every other
    /// test in this module.
    #[test]
    fn duplicate_definitions_reports_multiple_tokens_sorted_by_token() {
        let body = "\
# L

## T-1 — a

## T-1 — b

## R-1 — c

## R-1 — d
";
        let got = duplicate_definitions(body, &["R".to_string(), "T".to_string()]);
        let ids: Vec<&str> = got.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, vec!["R-1", "T-1"], "sorted by token: {got:?}");
    }

    /// A ledger with two `## R-147 — …` headings, seeded once inside the active
    /// project root and once outside it (a sibling project). The FIXTURE'S
    /// LOAD-BEARING DETAIL is the repeated token with different titles: the
    /// collision a cross-host merge produces is two entries that were each
    /// written independently, not a copy.
    ///
    /// Two-sided by construction, per Ruling 17: an absence assertion alone
    /// ("the foreign ledger is not reported") is monotone under an undispatched
    /// check, which would also produce silence. Asserting `found.len() == 1`
    /// AND that the survivor is the in-project row is what fails if scoping is
    /// absent (2 violations), fails if the check stops dispatching (0), and
    /// fails if it reports the wrong one.
    #[tokio::test]
    async fn entry_defined_twice_fires_on_a_duplicated_token_scoped_to_the_active_project() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        let cat = Catalog::open_in_memory().unwrap();
        let dup_body =
            "---\nentry_prefix: R\n---\n\n# L\n\n## R-147 — first\n\ntext\n\n## R-147 — second\n";
        seed_ledger(
            &cat,
            "bbbbbbbbbbbbbbbb",
            &active_root.join("docs/ledger.md"),
            dup_body,
        );
        seed_ledger(
            &cat,
            "cccccccccccccccc",
            &sibling_root.join("docs/ledger.md"),
            dup_body,
        );
        let ctx = checkout_ctx(cat, &active_root);
        let out = call(&ctx, json!({})).await.unwrap();
        let found = violations_named(&out, "entry_defined_twice");
        assert_eq!(
            found.len(),
            1,
            "the sibling-root duplicate must be scoped out and the in-project one kept: {out:#?}"
        );
        // The active project's document is read from its derived index: its row names it by
        // `rel_path` below the checkout, never by an absolute path, and carries no `checkout`
        // field (a row of another checkout would). The sibling's row would carry its own old id.
        assert_eq!(
            found[0]["path"].as_str().unwrap(),
            "docs/ledger.md",
            "the survivor must be the ACTIVE project's row: {found:#?}"
        );
        assert!(
            found[0].get("checkout").is_none() && found[0]["artifact_id"] != "cccccccccccccccc",
            "the survivor must not be the sibling's row: {found:#?}"
        );
        let detail = found[0]["detail"].as_str().unwrap();
        assert!(detail.contains("R-147"), "{detail}");
        // Pin the RENDERED line list as `duplicate_definitions` actually joins it
        // (`lines_str`, doctor.rs), not `detail.contains('7') && detail.contains("11")`
        // — that pair is trivially satisfied by the token `R-147` alone (it contains
        // both a '7' and, read across the dash, no "11", but a body with three or
        // more definitions could satisfy '7'/"11" from digits in unrelated line
        // numbers without `lines_str` ever being rendered correctly). The literal
        // "at lines 7, 11" can only be produced by the real 1-indexed heading lines
        // of this fixture's two `## R-147` headings, joined in order.
        assert!(
            detail.contains("at lines 7, 11"),
            "the rendered, comma-joined 1-indexed defining lines must reach the \
             message verbatim: {detail}"
        );
    }

    /// The negative direction, and the one that makes the test above discriminating.
    #[tokio::test]
    async fn entry_defined_twice_is_silent_on_a_clean_ledger() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "ledger",
            &tmp.path().join("ledger.md"),
            "---\nentry_prefix: R\n---\n\n# L\n\n## R-147 — one\n\n## R-148 — two\n",
        );
        let ctx = checkout_ctx(cat, tmp.path());
        let out = call(&ctx, json!({})).await.unwrap();
        assert!(
            violations_named(&out, "entry_defined_twice").is_empty(),
            "{out:#?}"
        );
    }

    /// Spec success criterion 2. A non-ledger with two identical definition headings
    /// declares no `entry_prefix`, so it owns no namespace and defines nothing.
    /// 24 of 27 trackers under docs/trackers/ are in this category.
    #[tokio::test]
    async fn entry_defined_twice_is_silent_on_a_non_ledger() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_ledger(
            &cat,
            "notaledger",
            &tmp.path().join("notaledger.md"),
            "---\nkind: doc\n---\n\n# Design\n\n## R-147 — quoted\n\n## R-147 — quoted again\n",
        );
        let ctx = checkout_ctx(cat, tmp.path());
        let out = call(&ctx, json!({})).await.unwrap();
        assert!(
            violations_named(&out, "entry_defined_twice").is_empty(),
            "{out:#?}"
        );
    }

    // ---- claim_liveness ---------------------------------------------------------------

    /// Seeds one profile dir holding one session row; returns the dir to pass in.
    pub(super) fn seed_session(
        root: &std::path::Path,
        session_id: &str,
        pid: i64,
        proc_start: &str,
    ) -> std::path::PathBuf {
        let dir = root.join(".claude").join("sessions");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("{pid}.json")),
            format!(
                r#"{{"pid":{pid},"sessionId":"{session_id}","cwd":"/repo",
                     "procStart":"{proc_start}","messagingSocketPath":"/sock/{pid}.sock",
                     "name":"codescout-zz"}}"#
            ),
        )
        .unwrap();
        dir
    }

    /// `live_pid: None` means nothing is running and no socket exists.
    ///
    /// `starttime` is **inert in every test that passes `live_pid: None`** — with no live
    /// pid the closure below never yields it, so those fixtures' `starttime` values carry
    /// no coverage and changing them proves nothing. It is load-bearing in exactly two
    /// places: `a_live_claim_…` (equal to the row's `procStart`, which is what makes the
    /// claim Live) and `a_recycled_pid_…` (deliberately unequal, which is what makes it
    /// `PidReused` rather than `SocketAbsent`).
    pub(super) struct TestProbe {
        pub(super) live_pid: Option<i64>,
        pub(super) starttime: String,
    }
    impl crate::librarian::session_registry::ProcProbe for TestProbe {
        fn starttime(&self, pid: i64) -> Option<String> {
            (Some(pid) == self.live_pid).then(|| self.starttime.clone())
        }
        fn socket_exists(&self, _path: &str) -> bool {
            self.live_pid.is_some()
        }
    }

    #[tokio::test]
    async fn a_live_claim_is_reported_informationally_with_a_pasteable_address() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "held",
            "taken",
            "claimed_by: sid-live\n",
            "body\n",
        );
        let sessions = seed_session(&root, "sid-live", 4242, "555");
        let ctx = ctx_rooted_at(cat, &root);
        let probe = TestProbe {
            live_pid: Some(4242),
            starttime: "555".into(),
        };

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_claim_liveness(&mut scope, &cat.conn, &[sessions], &probe).unwrap()
        };
        assert_eq!(v.len(), 1, "{v:#?}");
        assert_eq!(v[0].check, "claim_held_by_live_session");
        assert!(
            v[0].detail.contains("uds:/sock/4242.sock"),
            "must carry the paste-ready address: {}",
            v[0].detail
        );
        assert!(
            v[0].detail.to_lowercase().starts_with("informational"),
            "a non-defect row must announce itself as one: {}",
            v[0].detail
        );
    }

    #[tokio::test]
    async fn a_dead_claim_names_investigating_as_the_remedy() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "stale",
            "taken",
            "claimed_by: sid-dead\n",
            "body\n",
        );
        let sessions = seed_session(&root, "sid-dead", 4242, "555");
        let ctx = ctx_rooted_at(cat, &root);
        let probe = TestProbe {
            live_pid: None,
            starttime: "555".into(), // inert: `live_pid: None` means it is never yielded.
        };

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_claim_liveness(&mut scope, &cat.conn, &[sessions], &probe).unwrap()
        };
        assert_eq!(v.len(), 1, "{v:#?}");
        assert_eq!(v[0].check, "claim_held_by_dead_session");
        assert!(
            v[0].detail.contains("Demote to `investigating`"),
            "{}",
            v[0].detail
        );
        assert!(!v[0].detail.contains("Demote to `open`"), "{}", v[0].detail);
    }

    /// A recycled pid is a distinct `DeadReason` from a plain absent process — swapping the
    /// two arms' wording would pass every other test in this module, since they all reach
    /// `SocketAbsent` via `live_pid: None`.
    #[tokio::test]
    async fn a_recycled_pid_names_pid_reuse_as_the_reason() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "recycled",
            "taken",
            "claimed_by: sid-recycled\n",
            "body\n",
        );
        let sessions = seed_session(&root, "sid-recycled", 4242, "555");
        let ctx = ctx_rooted_at(cat, &root);
        let probe = TestProbe {
            live_pid: Some(4242),
            starttime: "999".into(),
        };

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_claim_liveness(&mut scope, &cat.conn, &[sessions], &probe).unwrap()
        };
        assert_eq!(v.len(), 1, "{v:#?}");
        assert_eq!(v[0].check, "claim_held_by_dead_session");
        assert!(
            v[0].detail
                .contains("the pid was recycled onto a stale row"),
            "must name pid reuse, not a gone process or absent socket: {}",
            v[0].detail
        );
        assert!(
            !v[0].detail.contains("no such process is running"),
            "{}",
            v[0].detail
        );
        assert!(
            !v[0].detail.contains("its messaging socket is gone"),
            "{}",
            v[0].detail
        );
    }

    /// The third bucket must not collapse into the second — they need different fixes,
    /// and on another machine EVERY foreign claim is unresolvable rather than dead.
    #[tokio::test]
    async fn an_unresolvable_claim_is_its_own_check_and_names_the_scope() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "foreign",
            "taken",
            "claimed_by: sid-elsewhere\n",
            "body\n",
        );
        let sessions = seed_session(&root, "sid-somebody-else", 1, "1");
        let ctx = ctx_rooted_at(cat, &root);
        let probe = TestProbe {
            live_pid: None,
            starttime: "1".into(), // inert: `live_pid: None` means it is never yielded.
        };

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_claim_liveness(
                &mut scope,
                &cat.conn,
                std::slice::from_ref(&sessions),
                &probe,
            )
            .unwrap()
        };
        assert_eq!(v.len(), 1, "{v:#?}");
        assert_eq!(
            v[0].check, "claim_unresolvable_here",
            "must NOT be reported as a dead claim"
        );
        // The SEEDED path, not the substring `.claude`: every host has a `.claude`
        // somewhere, so a hardcoded literal in the message would have satisfied the
        // weaker assertion while naming a scope this scan never searched.
        assert!(
            v[0].detail.contains(&sessions.display().to_string()),
            "a negative result must name the directories actually searched \
             (expected {}): {}",
            sessions.display(),
            v[0].detail
        );
    }

    #[tokio::test]
    async fn a_taken_bug_with_no_claimed_by_is_reported() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(&cat, &root, "unclaimed", "taken", "", "body\n");
        let sessions = seed_session(&root, "sid-x", 1, "1");
        let ctx = ctx_rooted_at(cat, &root);
        let probe = TestProbe {
            live_pid: None,
            starttime: "1".into(), // inert: `live_pid: None` means it is never yielded.
        };

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_claim_liveness(&mut scope, &cat.conn, &[sessions], &probe).unwrap()
        };
        assert_eq!(v.len(), 1, "{v:#?}");
        assert_eq!(
            v[0].check, "claim_without_claimant",
            "must NOT share a check name with the registry-miss case: {v:#?}"
        );
        assert!(
            v[0].detail.contains("no readable `claimed_by:`"),
            "must name the missing-claimant cause, not a registry search: {}",
            v[0].detail
        );
    }

    /// Only `status: taken` is examined.
    ///
    /// `assert!(v.is_empty())` alone is monotone under removal — a `scan_claim_liveness`
    /// that returned `Ok(vec![])` unconditionally, or one never reached at all, would
    /// pass it. The fourth bug is the positive control: the scan must find `d` and
    /// exactly `d`, so the test discriminates "filters correctly" from "finds nothing".
    #[tokio::test]
    async fn non_taken_statuses_are_not_examined() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(&cat, &root, "a", "open", "", "body\n");
        seed_live_bug(
            &cat,
            &root,
            "b",
            "investigating",
            "claimed_by: sid-dead\n",
            "body\n",
        );
        seed_live_bug(
            &cat,
            &root,
            "c",
            "fixed",
            "claimed_by: sid-dead\n",
            "body\n",
        );
        // The positive control. Same fixture, same claimed_by, same everything the three
        // above carry — only `status` differs, so its presence in the output isolates the
        // status filter as the discriminator. Remove it and this test can no longer tell
        // a working scan from a dead one.
        seed_live_bug(
            &cat,
            &root,
            "d",
            "taken",
            "claimed_by: sid-dead\n",
            "body\n",
        );
        let sessions = seed_session(&root, "sid-other", 1, "1");
        let ctx = ctx_rooted_at(cat, &root);
        let probe = TestProbe {
            live_pid: None,
            starttime: "1".into(), // inert: `live_pid: None` means it is never yielded.
        };

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_claim_liveness(&mut scope, &cat.conn, &[sessions], &probe).unwrap()
        };
        assert_eq!(
            v.len(),
            1,
            "exactly the `taken` bug is in scope, and it MUST be found: {v:#?}"
        );
        assert!(
            v[0].path.ends_with("d.md"),
            "the one finding must be the `taken` bug, not one of the other three: {v:#?}"
        );
    }

    /// M11: `DeadReason::ProcessGone` reaching the DOCTOR message.
    ///
    /// `session_registry` pins the production conjunction that produces the variant; what
    /// was unpinned is this module's `match reason` arm, so swapping its string with
    /// `SocketAbsent`'s stayed green. Reached by making the socket exist while the process
    /// does not — the one input shape the other tests here cannot produce, since they all
    /// use `live_pid: None`, which kills the socket and the process together.
    #[tokio::test]
    async fn a_gone_process_names_a_gone_process_not_an_absent_socket() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "gone",
            "taken",
            "claimed_by: sid-gone\n",
            "body\n",
        );
        let sessions = seed_session(&root, "sid-gone", 4242, "555");
        let ctx = ctx_rooted_at(cat, &root);
        // Socket present, process absent — the exact conjunction `ProcessGone` needs.
        struct SocketButNoProcess;
        impl crate::librarian::session_registry::ProcProbe for SocketButNoProcess {
            fn starttime(&self, _pid: i64) -> Option<String> {
                None
            }
            fn socket_exists(&self, _path: &str) -> bool {
                true
            }
        }

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_claim_liveness(&mut scope, &cat.conn, &[sessions], &SocketButNoProcess).unwrap()
        };
        assert_eq!(v.len(), 1, "{v:#?}");
        assert_eq!(v[0].check, "claim_held_by_dead_session");
        assert!(
            v[0].detail.contains("no such process is running"),
            "must name the gone process: {}",
            v[0].detail
        );
        assert!(
            !v[0].detail.contains("its messaging socket is gone")
                && !v[0].detail.contains("pid was recycled"),
            "must not borrow another arm's reason: {}",
            v[0].detail
        );
    }

    /// M1/M7: a row with NO `procStart` must not be described as a recycled pid.
    ///
    /// Both inputs used to take one arm, so the message asserted "the pid was recycled
    /// onto a stale row" about a row where the code had observed no start time at all.
    /// Paired with `a_recycled_pid_names_pid_reuse_as_the_reason` above, which holds the
    /// other direction: collapsing the variants back makes exactly one of the two red.
    #[tokio::test]
    async fn a_row_with_no_procstart_says_undeterminable_not_recycled() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "nostart",
            "taken",
            "claimed_by: sid-nostart\n",
            "body\n",
        );
        // Deliberately written without `seed_session`, because the omitted `procStart`
        // IS the fixture: restoring that key moves this test onto the Live path and it
        // stops testing anything.
        let dir = root.join(".claude").join("sessions");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("77.json"),
            r#"{"pid":77,"sessionId":"sid-nostart","cwd":"/repo",
                 "messagingSocketPath":"/sock/77.sock","name":"codescout-zz"}"#,
        )
        .unwrap();
        let ctx = ctx_rooted_at(cat, &root);
        let probe = TestProbe {
            live_pid: Some(77),
            // Load-bearing: a live pid makes this value reachable, so the ONLY thing
            // keeping the row off the Live path is the missing `procStart`.
            starttime: "555".into(),
        };

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_claim_liveness(&mut scope, &cat.conn, &[dir], &probe).unwrap()
        };
        assert_eq!(v.len(), 1, "{v:#?}");
        assert_eq!(v[0].check, "claim_held_by_dead_session");
        assert!(
            v[0].detail.contains("UNDETERMINABLE"),
            "must say liveness could not be determined: {}",
            v[0].detail
        );
        assert!(
            !v[0].detail.contains("pid was recycled onto a stale row"),
            "must NOT assert reuse the code never observed: {}",
            v[0].detail
        );
    }

    /// Important 4: on a host with no `.claude*` directory — a CI runner, a container, a
    /// second machine — the searched list is EMPTY and the detail used to render
    /// "… on this machine ()." An empty parenthetical is an unnamed scope, in the one
    /// check that cites the name-your-scope ADR by name. Also the Important 5 input: this
    /// is exactly what `home_dir() == None` now hands the scan.
    #[tokio::test]
    async fn an_empty_registry_set_names_that_condition_not_empty_parens() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "homeless",
            "taken",
            "claimed_by: sid-anything\n",
            "body\n",
        );
        let ctx = ctx_rooted_at(cat, &root);
        let probe = TestProbe {
            live_pid: None,
            starttime: "1".into(), // inert: `live_pid: None` means it is never yielded.
        };

        let v = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_claim_liveness(&mut scope, &cat.conn, &[], &probe).unwrap()
        };
        assert_eq!(
            v.len(),
            1,
            "the check must still run with zero registries, not go silent: {v:#?}"
        );
        assert_eq!(v[0].check, "claim_unresolvable_here");
        assert!(
            !v[0].detail.contains("()"),
            "must not render an empty parenthetical: {}",
            v[0].detail
        );
        assert!(
            v[0].detail.contains("no Claude Code session registries")
                && v[0].detail.contains("exist on this host"),
            "must name the empty-registry condition itself: {}",
            v[0].detail
        );
    }

    /// Important 3: the informational row must not be counted as a defect.
    ///
    /// Runs the REAL scan and the REAL `defect_count`, so a mutation to either is red.
    /// The dead claim is the positive control: without it, `defect_count` hardwired to
    /// `0` would pass. It must be an actual DEAD claim — a session ROW that resolves but
    /// whose process the probe reports gone — not an unresolvable one: `claim_unresolvable_here`
    /// is informational too (per `Check::is_informational`), so a positive control built
    /// from an unresolvable sessionId would silently stop pinning anything the moment that
    /// check joined the informational bucket.
    #[tokio::test]
    async fn a_live_claim_is_informational_and_a_dead_one_is_a_defect() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "held",
            "taken",
            "claimed_by: sid-live\n",
            "body\n",
        );
        let sessions = seed_session(&root, "sid-live", 4242, "555");
        let ctx = ctx_rooted_at(cat, &root);
        let probe = TestProbe {
            live_pid: Some(4242),
            starttime: "555".into(), // load-bearing: equal to the row's procStart => Live.
        };

        let live_only = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_claim_liveness(
                &mut scope,
                &cat.conn,
                std::slice::from_ref(&sessions),
                &probe,
            )
            .unwrap()
        };
        assert_eq!(live_only.len(), 1, "{live_only:#?}");
        assert_eq!(live_only[0].check, "claim_held_by_live_session");
        assert_eq!(
            defect_count(&live_only),
            0,
            "a correctly-held claim is the feature's SUCCESS state and must not be a \
             defect — counting it made `--fail-on-violations` exit 1 on a healthy repo"
        );

        // Positive control: a session ROW that resolves (unlike an unresolvable
        // sessionId, which is informational after the fix above and would not exercise
        // this bucket at all) but whose process the probe reports gone — pid 9999 is
        // never the probe's `live_pid`, so `starttime(9999)` is `None` and `resolve_one`
        // returns `Dead { reason: ProcessGone, .. }` before it ever looks at `procStart`.
        {
            let guard = ctx.catalog.lock();
            seed_live_bug(
                &guard,
                &root,
                "dead",
                "taken",
                "claimed_by: sid-dead\n",
                "body\n",
            );
        }
        seed_session(&root, "sid-dead", 9999, "111");
        let both = {
            let cat = ctx.catalog.lock();
            let mut scope =
                scope::DoctorScope::new(super::super::scope::Scope::All, &ctx, &cat.conn).unwrap();
            scan_claim_liveness(&mut scope, &cat.conn, &[sessions], &probe).unwrap()
        };
        assert_eq!(both.len(), 2, "{both:#?}");
        let dead = both
            .iter()
            .find(|v| v.artifact_id.as_deref() == Some("dead"))
            .unwrap_or_else(|| panic!("no violation for the dead claim's own artifact: {both:#?}"));
        assert_eq!(
            dead.check, "claim_held_by_dead_session",
            "the resolved-but-dead claim must fire its own check: {both:#?}"
        );
        assert_eq!(
            defect_count(&both),
            1,
            "a resolved-but-dead claim IS a defect and must be counted as one: {both:#?}"
        );
    }
    /// `scan_claim_liveness` emits FOUR distinct check names from one row loop (see the
    /// long comment at the `claim_without_claimant` gate) and each must be scoped
    /// independently — these four tests are the per-branch analogue of
    /// `conditional_past_due_does_not_report_a_row_under_a_sibling_root`, one per branch,
    /// so a regression that gates only the first branch reached cannot hide behind the
    /// other three still passing.
    #[tokio::test]
    async fn claim_without_claimant_does_not_report_a_row_under_a_sibling_root() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling_root).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(&cat, &sibling_root, "unclaimed", "taken", "", "body\n");
        let sessions = seed_session(&sibling_root, "sid-x", 1, "1");
        let ctx = ctx_rooted_at(cat, &active_root);
        let probe = TestProbe {
            live_pid: None,
            starttime: "1".into(),
        };

        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let v = {
            let cat = ctx.catalog.lock();
            scan_claim_liveness(&mut ds, &cat.conn, &[sessions], &probe).unwrap()
        };
        assert!(v.is_empty(), "{v:#?}");
        let scoped_out = ds
            .scoped_out()
            .get("claim_without_claimant")
            .cloned()
            .unwrap_or_default();
        assert_eq!(scoped_out.values().sum::<usize>(), 1, "{scoped_out:?}");
    }

    #[tokio::test]
    async fn claim_held_by_live_session_does_not_report_a_row_under_a_sibling_root() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling_root).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &sibling_root,
            "held",
            "taken",
            "claimed_by: sid-live\n",
            "body\n",
        );
        let sessions = seed_session(&sibling_root, "sid-live", 4242, "555");
        let ctx = ctx_rooted_at(cat, &active_root);
        let probe = TestProbe {
            live_pid: Some(4242),
            starttime: "555".into(),
        };

        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let v = {
            let cat = ctx.catalog.lock();
            scan_claim_liveness(&mut ds, &cat.conn, &[sessions], &probe).unwrap()
        };
        assert!(v.is_empty(), "{v:#?}");
        let scoped_out = ds
            .scoped_out()
            .get("claim_held_by_live_session")
            .cloned()
            .unwrap_or_default();
        assert_eq!(scoped_out.values().sum::<usize>(), 1, "{scoped_out:?}");
    }

    #[tokio::test]
    async fn claim_held_by_dead_session_does_not_report_a_row_under_a_sibling_root() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling_root).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &sibling_root,
            "stale",
            "taken",
            "claimed_by: sid-dead\n",
            "body\n",
        );
        let sessions = seed_session(&sibling_root, "sid-dead", 4242, "555");
        let ctx = ctx_rooted_at(cat, &active_root);
        let probe = TestProbe {
            live_pid: None,
            starttime: "555".into(),
        };

        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let v = {
            let cat = ctx.catalog.lock();
            scan_claim_liveness(&mut ds, &cat.conn, &[sessions], &probe).unwrap()
        };
        assert!(v.is_empty(), "{v:#?}");
        let scoped_out = ds
            .scoped_out()
            .get("claim_held_by_dead_session")
            .cloned()
            .unwrap_or_default();
        assert_eq!(scoped_out.values().sum::<usize>(), 1, "{scoped_out:?}");
    }

    #[tokio::test]
    async fn claim_unresolvable_here_does_not_report_a_row_under_a_sibling_root() {
        let tmp = tempfile::tempdir().unwrap();
        let active_root = tmp.path().join("active-project");
        let sibling_root = tmp.path().join("sibling-project");
        std::fs::create_dir_all(&active_root).unwrap();
        std::fs::create_dir_all(&sibling_root).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &sibling_root,
            "foreign",
            "taken",
            "claimed_by: sid-elsewhere\n",
            "body\n",
        );
        let sessions = seed_session(&sibling_root, "sid-somebody-else", 1, "1");
        let ctx = ctx_rooted_at(cat, &active_root);
        let probe = TestProbe {
            live_pid: None,
            starttime: "1".into(),
        };

        let mut ds = {
            let cat = ctx.catalog.lock();
            scope::DoctorScope::new(super::super::scope::Scope::Project, &ctx, &cat.conn).unwrap()
        };
        let v = {
            let cat = ctx.catalog.lock();
            scan_claim_liveness(&mut ds, &cat.conn, std::slice::from_ref(&sessions), &probe)
                .unwrap()
        };
        assert!(v.is_empty(), "{v:#?}");
        let scoped_out = ds
            .scoped_out()
            .get("claim_unresolvable_here")
            .cloned()
            .unwrap_or_default();
        assert_eq!(scoped_out.values().sum::<usize>(), 1, "{scoped_out:?}");
    }

    /// `summary` must publish BOTH numbers. A reader asking "how many rows will I see?"
    /// needs `total`; one asking "is anything wrong?" needs `defects`. Neither is
    /// derivable from the other, so redefining `total` in place would have traded one
    /// wrong number for another.
    ///
    /// Seeds one row of each kind and asserts membership by check name, not just the
    /// aggregate counts: `informational := total - defect_count(...)` and
    /// `defects := total - informational` make `defects + informational == total` true
    /// for every possible implementation of either — an identity, not a check, so a
    /// prior version of this test asserted exactly that and could not be reddened by any
    /// mis-partition. `claim_without_claimant` (malformed, locally repairable) stays a
    /// defect; `claim_unresolvable_here` (a foreign-host sessionId) is informational
    /// after the design-doc fix — see `Check::is_informational`.
    #[tokio::test]
    async fn summary_publishes_defects_and_informational_beside_total() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        // Defect: `taken` with no readable `claimed_by:` at all — malformed, and locally
        // repairable, so it stays a defect regardless of what registries exist on this host.
        seed_live_bug(&cat, &root, "malformed", "taken", "", "body\n");
        // Informational: a sessionId no local registry can resolve — a foreign-host claim
        // this repo cannot check, not this repo's defect to report as one.
        seed_live_bug(
            &cat,
            &root,
            "e2e-split",
            "taken",
            "claimed_by: sid-0000-no-such-session-anywhere\n",
            "body\n",
        );
        let ctx = checkout_ctx(cat, &root);

        let out = call(&ctx, json!({})).await.unwrap();
        let violations = out["violations"].as_array().expect("violations array");
        let named =
            |check: &str| -> usize { violations.iter().filter(|v| v["check"] == check).count() };
        assert_eq!(
            named("claim_without_claimant"),
            1,
            "the malformed record must fire its own defect: {violations:#?}"
        );
        assert_eq!(
            named("claim_unresolvable_here"),
            1,
            "the foreign sessionId must fire its own informational row: {violations:#?}"
        );

        let s = &out["summary"];
        let total = s["total"].as_u64().expect("summary.total");
        let defects = s["defects"].as_u64().expect("summary.defects");
        let informational = s["informational"].as_u64().expect("summary.informational");
        assert_eq!(total, 2, "exactly the two seeded rows: {s:#?}");
        assert_eq!(
            defects, 1,
            "only the malformed claim is a defect, by bucket membership: {s:#?}"
        );
        assert_eq!(
            informational, 1,
            "only the unresolvable claim is informational, per the corrected partition: {s:#?}"
        );
    }

    /// Guards the registration line, which no test above can observe. Deterministic on
    /// any machine: a sessionId this shape appears in no registry anywhere, so the
    /// unresolvable bucket is reached without depending on local sessions.
    #[tokio::test]
    async fn call_wires_scan_claim_liveness() {
        let (_tmp, root, _live) = git_fixture_with_commit();
        let cat = Catalog::open_in_memory().unwrap();
        seed_live_bug(
            &cat,
            &root,
            "e2e-claim",
            "taken",
            "claimed_by: sid-0000-no-such-session-anywhere\n",
            "body\n",
        );
        let ctx = checkout_ctx(cat, &root);

        let out = call(&ctx, json!({})).await.unwrap();

        assert_eq!(
            out["summary"]["by_check"]["claim_unresolvable_here"],
            json!(1),
            "call() must reach scan_claim_liveness; an unregistered check is silent: {out:#?}"
        );
    }

    #[test]
    fn closing_advisory_names_what_is_missing_and_the_section() {
        let none = closing_advisory(
            "bug",
            std::path::Path::new("docs/issues/2026-11-22-x.md"),
            "fixed",
            "## Summary\n\nFixed.\n",
        )
        .expect("fires");
        assert!(none.contains("no fix anchor"), "{none}");
        assert!(
            none.contains("## Fix provenance") && none.contains("no_fix_commit"),
            "{none}"
        );
        assert!(
            none.contains("docs/issues/_TEMPLATE.md") && !none.contains("get_guide"),
            "{none}"
        );
        assert!(none.contains("Archiving it will be refused"), "{none}");

        let sha_only = "## Fix provenance\n\n- **SHA:** `5a72304c` (`experiments`)\n";
        let pid = closing_advisory(
            "bug",
            std::path::Path::new("docs/issues/2026-11-22-x.md"),
            "mitigated",
            sha_only,
        )
        .expect("fires");
        assert!(
            pid.contains("no patch-id") && pid.contains("orphans"),
            "{pid}"
        );
        assert!(
            !pid.contains("no fix anchor"),
            "SHA-only must not be told it has nothing: {pid}"
        );

        // A patch-id on the SAME line as the SHA is not parsed, so the record is SHA-only.
        let same_line = "## Fix provenance\n\n- **SHA:** `5a72304c` **patch-id:** `e9f8df63b911`\n";
        assert_eq!(fix_anchor_gap(same_line), Some(FixAnchorGap::PatchId));
    }

    #[test]
    fn closing_advisory_is_silent_when_anchored_or_out_of_scope() {
        let pair = "## Fix provenance\n\n- **SHA:** `5a72304c` (`experiments`)\n- **patch-id:** `e9f8df63b911`\n";
        assert_eq!(fix_anchor_gap(pair), None);
        assert!(closing_advisory(
            "bug",
            std::path::Path::new("docs/issues/2026-11-22-x.md"),
            "fixed",
            pair,
        )
        .is_none());
        let nfc = "---\nkind: bug\nstatus: fixed\nno_fix_commit: doc note only\n---\n\nBody.\n";
        assert!(closing_advisory(
            "bug",
            std::path::Path::new("docs/issues/2026-11-22-x.md"),
            "fixed",
            nfc,
        )
        .is_none());
        for status in ["wontfix", "active", "open", "archived"] {
            assert!(
                closing_advisory(
                    "bug",
                    std::path::Path::new("docs/issues/2026-11-22-x.md"),
                    status,
                    "Body.\n",
                )
                .is_none(),
                "{status}"
            );
        }
        assert!(closing_advisory(
            "tracker",
            std::path::Path::new("docs/issues/2026-11-22-x.md"),
            "fixed",
            "Body.\n",
        )
        .is_none());
    }

    #[test]
    fn closing_advisory_points_at_a_file_that_states_the_fix_anchor_shape() {
        // The pointer names a file the repo ships, and the file states the shape this check reads
        // (the token half is `prompts::tests::bug_template_states_the_fix_anchor_grammar_doctor_enforces`).
        let template = include_str!("../../../docs/issues/_TEMPLATE.md");
        assert!(CLOSING_SECTION.contains("docs/issues/_TEMPLATE.md"));
        assert!(template.contains("## Fix provenance"));
    }
    const BOX_ENTRY_PATH: &str = "/r/docs/boxes/bugs/bugs/2026-11-22-x.md";

    /// A box entry's file as the lifecycle writes it: `kind: entry` and an `entry_kind`.
    fn box_entry(entry_kind: &str, status: &str, extra: &str) -> String {
        format!(
            "---\nkind: entry\nentry_kind: {entry_kind}\nstatus: {status}\n{extra}---\n\nBody.\n"
        )
    }

    #[test]
    fn a_box_entry_closed_fixed_without_the_pair_gets_the_advisory() {
        let content = box_entry("bug", "fixed", "");
        let adv = closing_advisory(
            "entry",
            std::path::Path::new(BOX_ENTRY_PATH),
            "fixed",
            &content,
        )
        .expect("fires");
        assert!(adv.contains("no fix anchor"), "{adv}");
        assert!(
            adv.contains("## Fix provenance") && adv.contains("no_fix_commit"),
            "{adv}"
        );
        assert!(adv.contains("codescout box bugs"), "{adv}");
        assert!(!adv.contains("docs/issues/_TEMPLATE.md"), "{adv}");
    }

    #[test]
    fn the_advisory_names_a_key_placeholder_when_the_path_is_in_no_box() {
        let content = box_entry("bug", "fixed", "");
        let adv = closing_advisory(
            "entry",
            std::path::Path::new("/r/docs/other/x.md"),
            "mitigated",
            &content,
        )
        .expect("fires");
        assert!(adv.contains("codescout box <key>"), "{adv}");
    }

    #[test]
    fn a_box_entry_of_another_kind_or_status_gets_no_advisory_and_no_refusal() {
        let path = std::path::Path::new(BOX_ENTRY_PATH);
        for (entry_kind, status) in [
            ("friction", "fixed"),
            ("friction", "mitigated"),
            ("bug", "wontfix"),
            ("bug", "superseded"),
            ("bug", "open"),
            ("bug", "zombie"),
        ] {
            let content = box_entry(entry_kind, status, "");
            assert!(
                closing_advisory("entry", path, status, &content).is_none(),
                "{entry_kind} {status}"
            );
            assert!(
                refuse_unanchored_archive("entry", status, &content, "move").is_ok(),
                "{entry_kind} {status}"
            );
        }
    }

    #[test]
    fn is_bug_record_is_exact_and_total() {
        assert!(is_bug_record("bug", "anything at all"));
        assert!(is_bug_record("entry", &box_entry("bug", "fixed", "")));
        for (kind, content) in [
            ("tracker", box_entry("bug", "fixed", "")),
            ("entry", box_entry("Bug", "fixed", "")),
            ("entry", box_entry("\"bug \"", "fixed", "")),
            ("entry", "no frontmatter at all".to_string()),
            ("entry", "---\nkind: entry\n---\n".to_string()),
            ("entry", "---\nentry_kind: [unclosed\n---\n".to_string()),
        ] {
            assert!(!is_bug_record(kind, &content), "{kind}: {content}");
        }
    }

    #[test]
    fn a_box_entry_archive_is_refused_without_the_pair_and_passes_with_it() {
        let none = box_entry("bug", "fixed", "");
        let err = refuse_unanchored_archive("entry", "fixed", &none, "move").unwrap_err();
        assert!(format!("{err:#}").contains("no fix anchor"), "{err:#}");
        let sha_only =
            format!("{none}## Fix provenance\n\n- **SHA:** `5a72304c` (`experiments`)\n");
        let err = refuse_unanchored_archive("entry", "fixed", &sha_only, "move").unwrap_err();
        assert!(format!("{err:#}").contains("patch-id"), "{err:#}");
        let pair = format!(
            "{none}## Fix provenance\n\n- **SHA:** `5a72304c` (`experiments`)\n- **patch-id:** `e9f8df63b911`\n"
        );
        assert!(refuse_unanchored_archive("entry", "fixed", &pair, "move").is_ok());
        let no_commit = box_entry("bug", "mitigated", "no_fix_commit: doc note only\n");
        assert!(refuse_unanchored_archive("entry", "mitigated", &no_commit, "move").is_ok());
    }

    #[test]
    fn a_box_or_collection_named_archive_is_no_archive_dir() {
        for no in [
            "/r/docs/boxes/archive/archive/x.md",
            "/r/docs/boxes/quality/archive/x.md",
            "/r/docs/boxes/archive/bugs/x.md",
            "docs/boxes/archive/archive/x.md",
            BOX_ENTRY_PATH,
        ] {
            assert!(!in_archive_dir(std::path::Path::new(no)), "{no}");
        }
        for yes in ["/r/docs/issues/archive/x.md", "docs/trackers/archive/x.md"] {
            assert!(in_archive_dir(std::path::Path::new(yes)), "{yes}");
        }
    }

    #[test]
    fn the_archive_refusal_of_a_box_entry_does_not_name_the_sweep_that_skips_it() {
        // Doctor's sweep selects `kind = 'bug'`: a box entry was never in its population, so the
        // refusal must not say that archiving takes the entry out of it.
        let none = box_entry("bug", "fixed", "");
        let err = format!(
            "{:#}",
            refuse_unanchored_archive("entry", "fixed", &none, "move").unwrap_err()
        );
        assert!(err.contains("no fix anchor"), "{err}");
        assert!(!err.contains("terminal_status_without_fix_anchor"), "{err}");
        let sha_only =
            format!("{none}## Fix provenance\n\n- **SHA:** `5a72304c` (`experiments`)\n");
        let err = format!(
            "{:#}",
            refuse_unanchored_archive("entry", "fixed", &sha_only, "move").unwrap_err()
        );
        assert!(err.contains("patch-id"), "{err}");
        assert!(!err.contains("fix_anchor_missing_patch_id"), "{err}");
    }

    #[test]
    fn the_archive_refusal_of_a_bug_file_still_names_the_sweep() {
        let err = format!(
            "{:#}",
            refuse_unanchored_archive("bug", "fixed", "## Summary\n\nFixed.\n", "move")
                .unwrap_err()
        );
        assert!(err.contains("terminal_status_without_fix_anchor"), "{err}");
        let sha_only = "## Fix provenance\n\n- **SHA:** `5a72304c` (`experiments`)\n";
        let err = format!(
            "{:#}",
            refuse_unanchored_archive("bug", "fixed", sha_only, "move").unwrap_err()
        );
        assert!(err.contains("fix_anchor_missing_patch_id"), "{err}");
    }
}
/// The doctor reads `.codescout/cc_session_id` out of every unregistered `.worktrees/` entry, and
/// the `gitdir` files of the registered ones: trees and files nobody vouches for.
/// docs/issues/2026-10-20-reads-of-repository-files-that-remain-unbounded-after-the-config-loader-fix.md
#[cfg(test)]
#[cfg(unix)]
mod worktree_residue_bounded_tests {
    use super::*;
    use crate::util::fs::special_file_fixtures::{make_fifo, within_deadline};

    const ID: &str = "0123abcd-4567-89ab-cdef-0123456789ab";

    fn dir_with_codescout() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        dir
    }

    /// A FIFO, or a link to one, as the session-id file held the doctor run.
    #[test]
    fn a_fifo_session_id_file_names_nobody_and_never_a_hang() {
        for linked in [false, true] {
            let dir = dir_with_codescout();
            let file = dir.path().join(".codescout").join("cc_session_id");
            if linked {
                let fifo = dir.path().join("elsewhere-pipe");
                make_fifo(&fifo);
                std::os::unix::fs::symlink(&fifo, &file).unwrap();
            } else {
                make_fifo(&file);
            }
            let got = within_deadline("worktree_residue_sessions on a FIFO", move || {
                let ids = worktree_residue_sessions(dir.path());
                drop(dir);
                ids
            });
            assert!(got.is_empty(), "linked={linked}: {got:?}");
        }
    }

    /// Control: a regular id file (and a link to one) is read and trimmed as before; a
    /// device link, an empty file, one that is not an id, and one over the limit name nobody.
    #[test]
    fn a_regular_session_id_file_is_read_and_the_others_name_nobody() {
        let dir = dir_with_codescout();
        let file = dir.path().join(".codescout").join("cc_session_id");
        std::fs::write(&file, format!("{ID}\n")).unwrap();
        assert_eq!(worktree_residue_sessions(dir.path()), vec![ID.to_string()]);

        std::fs::remove_file(&file).unwrap();
        let real = dir.path().join("real-id");
        std::fs::write(&real, format!(" {ID} ")).unwrap();
        std::os::unix::fs::symlink(&real, &file).unwrap();
        assert_eq!(worktree_residue_sessions(dir.path()), vec![ID.to_string()]);

        std::fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink("/dev/null", &file).unwrap();
        assert!(worktree_residue_sessions(dir.path()).is_empty(), "device");

        std::fs::remove_file(&file).unwrap();
        std::fs::write(&file, "").unwrap();
        assert!(worktree_residue_sessions(dir.path()).is_empty(), "empty");
        std::fs::write(&file, "not-a-session-id").unwrap();
        assert!(
            worktree_residue_sessions(dir.path()).is_empty(),
            "not an id"
        );

        // Exactly at the limit still names the id; one byte over names nobody. The id is padded
        // with spaces, which `trim()` drops, so a read without the length check would accept the
        // over-limit file and only that check can refuse it.
        let limit = crate::util::fs::MAX_SESSION_ID_FILE_BYTES as usize;
        let padded = |total: usize| format!("{ID}{}", " ".repeat(total - ID.len()));
        std::fs::write(&file, padded(limit)).unwrap();
        assert_eq!(
            worktree_residue_sessions(dir.path()),
            vec![ID.to_string()],
            "at the limit"
        );
        std::fs::write(&file, padded(limit + 1)).unwrap();
        assert!(
            worktree_residue_sessions(dir.path()).is_empty(),
            "oversized"
        );
    }

    /// An entry whose `gitdir` is a FIFO registers nothing and does not hold the scan; the
    /// regular entry beside it registers its worktree root.
    #[test]
    fn a_fifo_gitdir_entry_registers_nothing_and_the_scan_goes_on() {
        let dir = tempfile::tempdir().unwrap();
        let worktrees = dir.path().join("worktrees");
        std::fs::create_dir_all(worktrees.join("bad")).unwrap();
        std::fs::create_dir_all(worktrees.join("good")).unwrap();
        make_fifo(&worktrees.join("bad").join("gitdir"));
        std::fs::write(
            worktrees.join("good").join("gitdir"),
            "/work/trees/feat/.git\n",
        )
        .unwrap();
        let got = within_deadline("registered_worktree_roots, a gitdir FIFO", move || {
            let roots = registered_worktree_roots(&worktrees, |p| p.to_path_buf());
            drop(dir);
            roots
        });
        let want: std::collections::BTreeSet<PathBuf> =
            [PathBuf::from("/work/trees/feat")].into_iter().collect();
        assert_eq!(got, want);
    }

    /// Control: no `worktrees` directory registers nothing.
    #[test]
    fn a_missing_worktrees_directory_registers_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let got = registered_worktree_roots(&dir.path().join("worktrees"), |p| p.to_path_buf());
        assert!(got.is_empty());
    }
}
