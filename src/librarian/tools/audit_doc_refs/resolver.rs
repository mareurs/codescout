use super::severity;
use super::{RefCandidate, RefKind, Resolution, Severity, SeverityReason, Verdict};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The `.gitignore` matcher plus the index-derived directory set required to read
/// it correctly.
///
/// Bundled into one type rather than added as a second `ResolveCtx` field so the
/// fourteen tests that opt out with `gitignore: None` stay untouched.
pub struct TrackedIgnore {
    pub matcher: ignore::gitignore::Gitignore,
    /// Forward-slash relative directories holding at least one file in git's index,
    /// plus `""` for the repo root.
    ///
    /// `.gitignore` has no effect on paths already tracked, so a directory that
    /// holds tracked files is not "a location git will never track" — which is the
    /// question `is_gitignored` actually needs answered. An empty set means
    /// *unknown* and restores the prior behaviour of trusting the matcher alone.
    pub tracked_dirs: std::collections::HashSet<String>,
}

/// Why a language's symbol resolutions could not be completed.
///
/// The three causes are not interchangeable, and the field these used to feed —
/// `scan_meta.lsp_languages_offline` — asserted the rarest of them about all three.
/// [`Self::LspBehindIndex`] is the sharp case: that branch fires only when the server
/// **answered**, so reporting it as "offline" is a false statement about a live
/// dependency. It is not a harmless word — on 2026-08-16 a tracker-hygiene sweep read
/// `lsp_languages_offline: ["rust"]`, concluded rust-analyzer was down, and discarded a
/// scan whose numbers were fine; `references()` answered from that same server seconds
/// later.
///
/// Note what this does NOT change: `scan_meta.degraded` staying `true` for
/// `LspBehindIndex` is correct and deliberate. A mid-index server silently costs 60-69
/// resolutions, which is why `docs/issues/archive/2026-08-06-audit-doc-refs-gate-is-nondeterministic.md`
/// added that branch. The coverage really was incomplete. Only the word "offline" was wrong.
///
/// See `docs/issues/archive/2026-08-16-audit-doc-refs-calls-a-warming-lsp-offline.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DegradedCause {
    /// No language server is wired for this scan at all — `ctx.lsp` is `None`.
    /// The only cause for which "offline" was ever an honest word.
    NoServer,
    /// The server answered, but returned a symbol tree without a name tree-sitter finds
    /// in the same file: it is mid-index. Transient — re-running against the same warm
    /// server resolves it. The server is provably up.
    LspBehindIndex,
    /// The server did not answer within `LSP_FIRST_CALL_BUDGET`. Usually a cold start,
    /// and usually transient, but indistinguishable from a hung server without probing
    /// further — so it is reported as what it is, not as either guess.
    NoAnswerWithinBudget,
}

impl DegradedCause {
    /// The `snake_case` name this serializes as, for prose and template rendering.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoServer => "no_server",
            Self::LspBehindIndex => "lsp_behind_index",
            Self::NoAnswerWithinBudget => "no_answer_within_budget",
        }
    }
}

pub struct ResolveCtx<'a> {
    pub repo_root: &'a Path,
    pub memory_globs: &'a [globset::Glob],
    pub lsp: Option<std::sync::Arc<dyn crate::lsp::ops::LspProvider>>,
    /// Languages whose resolutions were incomplete, each paired with why.
    ///
    /// The cause is carried rather than discarded because the three are not
    /// interchangeable — see [`DegradedCause`]. Collapsing them to a bare language name
    /// is what let a live, answering server be reported as offline.
    pub degraded_languages: std::cell::RefCell<Vec<(String, DegradedCause)>>,
    /// Basename → list of relative paths in the workspace. Used by
    /// `resolve_file_path` as a fallback when a bare basename (no `/`) doesn't
    /// literally exist at the repo root. Built once per audit run in
    /// `mod.rs::call`. Empty disables the fallback: a miss is `Verdict::Missing`, unless
    /// `basename_index_truncated` is set, in which case a bare-basename miss is `Unknown`.
    pub basename_index: std::collections::HashMap<String, Vec<std::path::PathBuf>>,
    /// `true` when `basename_index` was built from a walk that hit its file cap, so
    /// it is a prefix of the workspace. A basename absent from it is then "not
    /// reached", and `try_basename_fallback` reports `Unknown`, never `Missing`.
    pub basename_index_truncated: bool,
    /// Compiled `.gitignore` for the repo plus the index-derived directory set
    /// needed to read it correctly, used by `is_gitignored` to cap findings whose
    /// absence is the normal state. `None` disables the cap (every ref is treated
    /// as tracked), which is the behaviour tests get unless they opt in.
    pub gitignore: Option<TrackedIgnore>,
    /// Every artifact id the catalog currently resolves. Built once per audit run in
    /// `mod.rs::call`, the same way `basename_index` is.
    ///
    /// This is the one lookup in this module that the filesystem cannot answer. Every
    /// other [`RefKind`] asks "does this path exist"; an artifact id asks "does the
    /// catalog still key this", and after `doc(action="move")` those two disagree —
    /// the file is right there, under a name whose hash is different.
    ///
    /// `None` disables the check, treating every id as resolved. That is what keeps
    /// the 27 existing resolver tests behaviourally unchanged without editing their
    /// expectations, and it mirrors `gitignore` above. A caller that wants the check
    /// must opt in, which for the real audit is `mod.rs::call`.
    pub live_artifact_ids: Option<std::collections::HashSet<String>>,
    /// `true` on the derived path (E4d-R7): a 16-hex citation is then a legacy form to migrate
    /// to `[[key]]`, classified [`Verdict::LegacyId`] where the old catalog cannot call it dead,
    /// and [`Verdict::ArtifactMissing`] only where a non-empty catalog does not resolve it.
    /// `false` keeps the old three-line answer (live, own id, dead) byte for byte.
    ///
    /// A flag and not the derived index itself: resolution here is synchronous, and the one
    /// thing the index adds, the `[[key]]` of a resolved document, is filled into `notes` by a
    /// pass in `mod.rs::call` that opens the index only if some finding needs it.
    pub legacy_id_lint: bool,
}

pub fn resolve_ref(c: &RefCandidate, ctx: &ResolveCtx<'_>) -> Resolution {
    match c.ref_kind {
        RefKind::FilePath => resolve_file_path(c, ctx),
        RefKind::FileLine => resolve_file_line(c, ctx),
        RefKind::FileSymbol => resolve_file_symbol(c, ctx),
        RefKind::ModulePath => resolve_module_path_v1(c, ctx),
        RefKind::Link => resolve_link(c, ctx),
        RefKind::ArtifactId => resolve_artifact_id(c, ctx),
    }
}

/// Resolve a 16-hex artifact id against the catalog.
///
/// The only resolver here that never touches the filesystem. `id = sha256(abs_path)`
/// means the file a dead id names is usually still on disk — it just lives at a new
/// path now, so its hash changed. Asking the filesystem would answer the wrong
/// question and answer it reassuringly.
///
/// Mirrors `link_scan::resolve::resolve`'s `CitationKind::ArtifactId` arm, including
/// the self-citation carve-out: a document that quotes its OWN id is labelling itself,
/// not pointing at something missing, and every tracker that records its artifact id in
/// its own header would otherwise report as broken.
fn resolve_artifact_id(c: &RefCandidate, ctx: &ResolveCtx<'_>) -> Resolution {
    let resolved = || Resolution {
        verdict: Verdict::Resolved,
        severity: Severity::Low,
        severity_reason: SeverityReason::PolicyDefault,
        notes: None,
    };
    // The derived path (E4d-R7) has its own three-way answer, and the old one stays below it
    // untouched, so a repository that has not opted in is classified exactly as before.
    if ctx.legacy_id_lint {
        return resolve_legacy_id(c, ctx);
    }
    // No id set supplied: the check is switched off for this run, not passing.
    //
    // An EMPTY set is deliberately NOT treated as "switched off" here, and the placement is
    // the point: this function answers "is this id live", so an empty set honestly means
    // "none are", which is what three sibling tests use as their fixture. The policy that an
    // empty ARTIFACT TABLE means "the catalog was never built on this host" is a fact about
    // the catalog read, not about set membership, and it lives at that read —
    // `mod.rs::live_ids_or_disabled`.
    let Some(live) = ctx.live_artifact_ids.as_ref() else {
        return resolved();
    };
    if live.contains(&c.raw_ref) {
        return resolved();
    }
    let own = crate::librarian::ids::artifact_id_from_abs(&ctx.repo_root.join(&c.md_file));
    if own == c.raw_ref {
        return resolved();
    }
    verdict_with_drops_for_ref(
        Verdict::ArtifactMissing,
        &c.raw_ref,
        Path::new(&c.md_file),
        c.position,
        ctx,
    )
}
/// The note of a [`Verdict::LegacyId`] finding when the document's key is not known: the plain
/// remedy. A document whose key the derived index gives is told its own (`legacy_id_note`).
pub(super) const LEGACY_ID_REMEDY: &str =
    "a legacy artifact id (a hash of the file's absolute path, \
     which changes when the file moves); cite the document by its key, written [[key]]";

/// The note of a [`Verdict::LegacyId`] finding for a document whose derived key is `key`.
pub(super) fn legacy_id_note(key: &str) -> String {
    format!("a legacy artifact id; cite this document by its key, as [[{key}]]")
}

/// The derived path's answer for a 16-hex citation (E4d-R7), in three parts:
///
/// 1. the document quotes its own id: `Resolved`, the self-citation carve-out
///    [`resolve_artifact_id`] documents, kept so a header that labels itself stays quiet;
/// 2. the old catalog is unreadable or empty (`None`, CI's case), or it resolves the id:
///    [`Verdict::LegacyId`], `Low`, with the plain remedy in `notes`;
/// 3. the catalog is non-empty and does not resolve the id: [`Verdict::ArtifactMissing`], with the
///    drops `verdict_with_drops_for_ref` applies, as on the old path. A dead id on a developer
///    machine still gates, and the dead-id pre-commit hook still refuses it.
///
/// Never touches the derived index: the `[[key]]` of a resolved document is filled into `notes`
/// afterwards, by a pass that opens the index only when a finding needs it.
fn resolve_legacy_id(c: &RefCandidate, ctx: &ResolveCtx<'_>) -> Resolution {
    let own = crate::librarian::ids::artifact_id_from_abs(&ctx.repo_root.join(&c.md_file));
    match legacy_id_verdict(&c.raw_ref, &own, ctx.live_artifact_ids.as_ref()) {
        Verdict::Resolved => Resolution {
            verdict: Verdict::Resolved,
            severity: Severity::Low,
            severity_reason: SeverityReason::PolicyDefault,
            notes: None,
        },
        Verdict::ArtifactMissing => verdict_with_drops_for_ref(
            Verdict::ArtifactMissing,
            &c.raw_ref,
            Path::new(&c.md_file),
            c.position,
            ctx,
        ),
        _ => Resolution {
            verdict: Verdict::LegacyId,
            severity: severity::default_severity(Verdict::LegacyId),
            severity_reason: SeverityReason::PolicyDefault,
            notes: Some(LEGACY_ID_REMEDY.to_owned()),
        },
    }
}

/// The derived path's verdict on the 16-hex citation `raw` written in the document whose own id
/// is `own_id`, against `live`, the old catalog's ids (`None` when it is empty or unreadable, see
/// [`super::live_artifact_ids`]): [`Verdict::Resolved`] for the document's own id (the
/// self-citation carve-out), [`Verdict::ArtifactMissing`] for an id a non-empty catalog does not
/// hold, and [`Verdict::LegacyId`] otherwise (E4d-R7). [`resolve_legacy_id`] gives it severity
/// and notes; the derived `link_scan` report splits its hex hits by it (E4d-P1).
pub(crate) fn legacy_id_verdict(
    raw: &str,
    own_id: &str,
    live: Option<&std::collections::HashSet<String>>,
) -> Verdict {
    if own_id == raw {
        Verdict::Resolved
    } else if live.is_some_and(|live| !live.contains(raw)) {
        Verdict::ArtifactMissing
    } else {
        Verdict::LegacyId
    }
}

fn resolve_file_path(c: &RefCandidate, ctx: &ResolveCtx<'_>) -> Resolution {
    if points_outside_project(&c.raw_ref) {
        return outside_project();
    }
    let path = ctx.repo_root.join(&c.raw_ref);
    if path.exists() {
        return Resolution {
            verdict: Verdict::Resolved,
            severity: Severity::Low,
            severity_reason: SeverityReason::PolicyDefault,
            notes: None,
        };
    }
    // Basename fallback: conversational mentions of files without their full
    // path (e.g. `docling_reader.py` instead of `src/mrv/readers/docling_reader.py`).
    // See `docs/issues/archive/2026-05-17-audit-doc-refs-basename-false-positives.md`.
    if let Some(r) = try_basename_fallback(&c.raw_ref, ctx) {
        return r;
    }
    verdict_with_drops_for_ref(
        Verdict::Missing,
        &c.raw_ref,
        Path::new(&c.md_file),
        c.position,
        ctx,
    )
}

/// The basename-fallback lookup key for `raw_ref`, or `None` when the ref carries
/// real path structure and must therefore resolve positionally.
///
/// A leading `./` is stripped before the no-slash test. That slash is not structure —
/// it is a "relative to here" marker — and it used to disqualify the ref from the
/// fallback while buying nothing on the positional attempt: `resolve_file_path` joins
/// against `repo_root`, so `./x.j2` becomes `<root>/./x.j2` and fails for any file not
/// sitting at the repo root. The two facts together put every `./`-prefixed ref in a
/// dead zone — unresolvable positionally AND ineligible for the fallback that exists
/// for exactly the "named without its full path" case.
///
/// What walked into it was a doc quoting Rust: `include_str!("./render_template.j2")`.
/// The tokenizer splits on `(` and `"`, so the macro context is gone by classification
/// time; the surviving token's `./` is resolved by rustc against the containing `.rs`
/// file, which is not a base any consumer of this function knows. Falling through to
/// the basename index is the honest answer — it resolves a unique target and reports an
/// ambiguous one, so a genuinely missing include is still caught.
///
/// Only one leading `./` is stripped. `././x` and `../x` keep their slashes and stay
/// positional, which is correct: `..` names a location relative to a base this resolver
/// does not have.
///
/// See `docs/issues/archive/2026-08-17-audit-doc-refs-misreads-include-str-arg-as-doc-relative.md`.
fn basename_candidate(raw_ref: &str) -> Option<&str> {
    let stripped = raw_ref.strip_prefix("./").unwrap_or(raw_ref);
    if stripped.is_empty() || stripped.contains('/') {
        return None;
    }
    Some(stripped)
}

/// Look up `raw_ref` in the basename index when it has no `/`. Returns
/// `Some(Resolution)` with `ResolvedBasename` (single hit), `AmbiguousBasename`
/// (multiple hits), or — when the lookup found nothing in an index that was cut
/// off at its file cap — `Unknown`/`BasenameIndexTruncated`. `None` means "no
/// match in a COMPLETE index — caller should fall through to the default missing
/// verdict".
///
/// The truncated-index arm lives here, not at each caller's `Missing` fallthrough,
/// so every ref kind that consults the index (`file_path`, `file_line`,
/// `file_symbol`, `link`) inherits it: `Missing` asserts the file does not exist,
/// and a miss against a prefix of the tree cannot assert that. A ref carrying real
/// path structure never reaches the index (`basename_candidate` is `None`), so its
/// `Missing` is unaffected.
fn try_basename_fallback(raw_ref: &str, ctx: &ResolveCtx<'_>) -> Option<Resolution> {
    let key = basename_candidate(raw_ref)?;
    let matches = match ctx.basename_index.get(key) {
        Some(m) if !m.is_empty() => m,
        _ if ctx.basename_index_truncated => {
            return Some(Resolution {
                verdict: Verdict::Unknown,
                severity: Severity::Low,
                severity_reason: SeverityReason::BasenameIndexTruncated,
                notes: Some(
                    "not found on disk or in the basename index, but the index \
                     was truncated at its file cap, so the file may exist in the \
                     un-indexed part of the tree; cite it by path to verify \
                     (LIBRARIAN_AUDIT_MAX_INDEXED_FILES raises the cap)"
                        .to_string(),
                ),
            });
        }
        _ => return None,
    };
    match matches.len() {
        1 => Some(Resolution {
            verdict: Verdict::ResolvedBasename,
            severity: Severity::Low,
            severity_reason: SeverityReason::BasenameMatch,
            notes: Some(if ctx.basename_index_truncated {
                // Exactly one INDEXED copy is not proof of exactly one copy: say so.
                format!(
                    "resolved by basename to {} (the only copy in the basename index, which \
                     was truncated at its file cap, so a same-named file may exist in the \
                     un-indexed part of the tree; cite the path to be certain)",
                    matches[0].display()
                )
            } else {
                format!("resolved by basename to {}", matches[0].display())
            }),
        }),
        n => {
            let preview: Vec<String> = matches
                .iter()
                .take(5)
                .map(|p| p.display().to_string())
                .collect();
            let suffix = if n > 5 {
                format!(", and {} more", n - 5)
            } else {
                String::new()
            };
            Some(Resolution {
                verdict: Verdict::AmbiguousBasename,
                severity: Severity::Med,
                severity_reason: SeverityReason::BasenameAmbiguous,
                notes: Some(format!(
                    "basename matches {} files: {}{}",
                    n,
                    preview.join(", "),
                    suffix
                )),
            })
        }
    }
}
/// The verdict for a `path:line` / `path::symbol` ref whose file was taken from a SINGLE
/// entry of a TRUNCATED basename index, when the check against that copy came out negative.
///
/// One indexed copy is "a" copy, not "the" copy: the index is a prefix of the tree, so a
/// same-named twin — the one the doc may actually cite — can sit in the un-indexed tail.
/// Judging the line or symbol against the copy we happen to see and calling it
/// `line_oob`/`symbol_missing` would be a false claim about a file the doc may cite
/// correctly. A POSITIVE on the copy is left alone (it can only be a false "ok", never a
/// false "broken"); only the negative is demoted, to `Unknown` at `Low` — never above the
/// `Med` the old verdict carried.
fn indexed_copy_unproven(copy: &Path, ctx: &ResolveCtx<'_>) -> Resolution {
    let rel = copy.strip_prefix(ctx.repo_root).unwrap_or(copy);
    Resolution {
        verdict: Verdict::Unknown,
        severity: Severity::Low,
        severity_reason: SeverityReason::BasenameIndexTruncated,
        notes: Some(format!(
            "the only copy in the basename index is {}, but the index was truncated at its \
             file cap, so a same-named file the doc may mean can exist in the un-indexed part \
             of the tree; the line/symbol was not judged against it; cite the path to verify \
             (LIBRARIAN_AUDIT_MAX_INDEXED_FILES raises the cap)",
            rel.display()
        )),
    }
}

/// The single indexed path for a basename-shaped ref, if exactly one exists.
///
/// `try_basename_fallback` answers "what verdict?"; this answers "which file?",
/// which is what a line-range check needs before it can range-check anything.
/// Shares `basename_candidate`'s eligibility rule so the two cannot disagree about
/// which refs are basename-shaped — including the leading-`./` case.
fn unique_basename_path(raw_ref: &str, ctx: &ResolveCtx<'_>) -> Option<std::path::PathBuf> {
    match ctx
        .basename_index
        .get(basename_candidate(raw_ref)?)?
        .as_slice()
    {
        [only] => Some(ctx.repo_root.join(only)),
        _ => None,
    }
}
/// Depth-first search for `name` anywhere in a document-symbol tree.
///
/// `document_symbols` returns a TREE — `convert_document_symbols` nests impl
/// methods and class members under their parent — so a flat `iter()` over the top
/// level only ever sees free functions and type declarations. Every `Type::method`
/// reference in the docs was reported `symbol_missing` for that reason:
/// `src/server.rs::from_parts` names a child of `impl CodeScoutServer`, not a
/// top-level symbol.
///
/// Matches the bare `name` or the slash-joined `name_path`, so both
/// `src/server.rs::from_parts` and `src/server.rs::CodeScoutServer/from_parts`
/// resolve — `is_symbol_suffix` already admits `/`, so docs use both shapes.
fn symbol_tree_contains(syms: &[crate::lsp::SymbolInfo], name: &str) -> bool {
    syms.iter()
        .any(|s| s.name == name || s.name_path == name || symbol_tree_contains(&s.children, name))
}

/// Does tree-sitter find `name` in `path`?
///
/// This is a **readiness oracle, not a second resolver.** A language server that has
/// accepted a `documentSymbol` request but has not finished indexing answers with an
/// empty or partial tree, and `resolve_file_symbol` used to take that as authoritative
/// absence — the branch even said so: *"the LSP responded (not offline), so an empty
/// symbol list means the symbol genuinely isn't there."* That is false during warm-up.
/// tree-sitter parses the file on the spot with no index and no server, so when the two
/// disagree it is the server that is behind, not the doc that is wrong.
///
/// Same discrimination `symbols` already makes when it marks output `"lsp": "warming"`,
/// reused here rather than reinvented.
///
/// A parse error or an unsupported language yields `false`, which falls back to the
/// previous behaviour (`SymbolMissing`) rather than inventing a verdict out of a failed
/// parse. Erring toward the old answer keeps this change from manufacturing new
/// `Unknown`s on languages tree-sitter cannot read.
fn ast_has_symbol(repo_root: &Path, path: &Path, name: &str) -> bool {
    // `extract_symbols` reads the file itself, outside the librarian: the read door is asked
    // first, so a doc-cited path that resolves outside the repository is never parsed. The
    // answer is a yes/no, and a refused path answers like an unparseable one.
    if crate::librarian::read_door::ReadDoor::new(vec![repo_root.to_path_buf()])
        .refusal(path)
        .is_some()
    {
        return false;
    }
    crate::ast::extract_symbols(path)
        .map(|syms| symbol_tree_contains(&syms, name))
        .unwrap_or(false)
}

fn resolve_file_line(c: &RefCandidate, ctx: &ResolveCtx<'_>) -> Resolution {
    let (path_str, line_str) = c.raw_ref.rsplit_once(':').expect("file_line invariant");
    if points_outside_project(path_str) {
        return outside_project();
    }
    let direct = ctx.repo_root.join(path_str);
    // Same basename shorthand `resolve_file_path` already accepts, for the same
    // reason: an ADR citing `process.rs:66-135` means the repo's one
    // `process.rs`, and range-checking it is more useful than calling it
    // missing. Without this the two ref kinds disagree about identical path
    // parts — see
    // `docs/issues/archive/2026-08-06-audit-doc-refs-misreads-symbol-paths-as-files.md`.
    let (path, indexed_copy_only) = if direct.exists() {
        (direct, false)
    } else if let Some(resolved) = unique_basename_path(path_str, ctx) {
        // One indexed copy. On a truncated index that is not proof of uniqueness.
        (resolved, ctx.basename_index_truncated)
    } else {
        return try_basename_fallback(path_str, ctx).unwrap_or_else(|| {
            verdict_with_drops_for_ref(
                Verdict::Missing,
                path_str,
                Path::new(&c.md_file),
                c.position,
                ctx,
            )
        });
    };
    // Parse `N` (single line) or `N-M` (line range). Range covers two checks:
    // both endpoints in bounds, and start <= end.
    let (start, end): (u32, u32) = if let Some((a, b)) = line_str.split_once('-') {
        (a.parse().unwrap_or(0), b.parse().unwrap_or(0))
    } else {
        let n: u32 = line_str.parse().unwrap_or(0);
        (n, n)
    };
    let total = crate::librarian::read_door::ReadDoor::new(vec![ctx.repo_root.to_path_buf()])
        .text(&path)
        .map(|s| s.lines().count() as u32)
        .unwrap_or(0);
    if start == 0 || end == 0 || start > end || end > total {
        if indexed_copy_only {
            indexed_copy_unproven(&path, ctx)
        } else {
            verdict_with_drops(Verdict::LineOob, Path::new(&c.md_file), ctx.memory_globs)
        }
    } else {
        Resolution {
            verdict: Verdict::Resolved,
            severity: Severity::Low,
            severity_reason: SeverityReason::PolicyDefault,
            notes: None,
        }
    }
}

fn resolve_link(c: &RefCandidate, ctx: &ResolveCtx<'_>) -> Resolution {
    if c.raw_ref.starts_with("http://") || c.raw_ref.starts_with("https://") {
        return Resolution {
            verdict: Verdict::External,
            severity: Severity::Low,
            severity_reason: SeverityReason::PolicyDefault,
            notes: None,
        };
    }
    if let Some(anchor) = c.raw_ref.strip_prefix('#') {
        let target_md = ctx.repo_root.join(&c.md_file);
        if let Ok(text) =
            crate::librarian::read_door::ReadDoor::new(vec![ctx.repo_root.to_path_buf()])
                .text(&target_md)
        {
            let slugs: std::collections::HashSet<String> = text
                .lines()
                .filter_map(|l| {
                    let trimmed = l.trim_start();
                    if trimmed.starts_with('#') {
                        Some(slugify(trimmed.trim_start_matches('#').trim()))
                    } else {
                        None
                    }
                })
                .collect();
            if slugs.contains(&slugify(anchor)) {
                return Resolution {
                    verdict: Verdict::Resolved,
                    severity: Severity::Low,
                    severity_reason: SeverityReason::PolicyDefault,
                    notes: None,
                };
            }
        }
        return verdict_with_drops(
            Verdict::AnchorMissing,
            Path::new(&c.md_file),
            ctx.memory_globs,
        );
    }

    // A cross-file link may carry a fragment: `../concepts/lite-stack.md#the-tradeoff`
    // addresses a heading inside another page. Only the path part names a file, so
    // strip the fragment before touching the filesystem — otherwise the whole
    // string is stat'd and an existing page is reported as a missing file. The
    // fragment itself is deliberately not validated across files: mdBook's slug
    // rules are its own, and a wrong-slug guess would trade these false positives
    // for a new set.
    let path_part = c
        .raw_ref
        .split_once('#')
        .map(|(p, _)| p)
        .unwrap_or(&c.raw_ref);
    if path_part.is_empty() {
        return Resolution {
            verdict: Verdict::Resolved,
            severity: Severity::Low,
            severity_reason: SeverityReason::PolicyDefault,
            notes: None,
        };
    }

    // fs-scheme link → resolve per markdown convention.
    //
    // Refs starting with `./` or `../` are *explicitly* relative to the file
    // containing the link. Joining them to repo_root would resolve
    // `docs/agents/foo.md` → `../manual/X.md` against repo_root and miss the
    // intended `docs/manual/X.md`. Anchor to md_file.parent() so the OS's `..`
    // lookup walks from the right base.
    //
    // A ref with no explicit prefix is ambiguous, because this repo genuinely
    // holds two conventions:
    //   * `docs/manual/src/**` is an mdBook, where an internal link MUST be
    //     page-relative — `[x](configuration/project-toml.md)` from
    //     `src/architecture.md` addresses `src/configuration/project-toml.md`,
    //     and writing it repo-root-relative would break the rendered book.
    //   * elsewhere under `docs/`, the house style writes such refs
    //     repo-root-relative even from a subdirectory.
    // Accept either. Existence under one convention is proof the author meant
    // that one, and reporting a link the reader can follow is the bug worth
    // avoiding. Page-relative is tried first because it is the markdown standard.
    let md_dir = ctx
        .repo_root
        .join(&c.md_file)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| ctx.repo_root.to_path_buf());
    let resolved = if path_part.starts_with("./") || path_part.starts_with("../") {
        md_dir.join(path_part).exists()
    } else {
        md_dir.join(path_part).exists() || ctx.repo_root.join(path_part).exists()
    };
    if resolved {
        return Resolution {
            verdict: Verdict::Resolved,
            severity: Severity::Low,
            severity_reason: SeverityReason::PolicyDefault,
            notes: None,
        };
    }
    // Only UNPREFIXED links get the basename fallback. A `./` or `../` link is
    // explicitly positioned by its author and was resolved above against md_dir,
    // which is the base it names; a same-basename file elsewhere in the tree is not
    // what it points at, and accepting one would silence a genuinely broken relative
    // link. This guard is load-bearing only because `basename_candidate` now strips a
    // leading `./` — before that, such a ref fell out of the fallback on its own slash,
    // so the guard restates the old behaviour explicitly rather than changing it.
    if !path_part.starts_with("./") && !path_part.starts_with("../") {
        if let Some(mut r) = try_basename_fallback(path_part, ctx) {
            if r.severity_reason == SeverityReason::BasenameIndexTruncated {
                // A link target is explicit intent to point at a local file, so its miss was
                // `high`. On a truncated index it is unproven, not absent: `Unknown`, and by
                // the band convention `default_severity` documents for a non-deterministic
                // answer, `med` — "keeps the report and takes the non-determinism out of the
                // exit code" for `--fail-on high`, while a `--fail-on med` gate still sees it.
                // Never above what the `Missing` would have carried (an archived or memory
                // document's link was already dropped).
                let would_be =
                    verdict_with_drops(Verdict::Missing, Path::new(&c.md_file), ctx.memory_globs)
                        .severity;
                r.severity = if would_be == Severity::High {
                    Severity::Med
                } else {
                    would_be
                };
            }
            return r;
        }
    }
    verdict_with_drops(Verdict::Missing, Path::new(&c.md_file), ctx.memory_globs)
}

/// v1: module_path candidates are reported as Unknown without consulting LSP.
/// Workspace symbol search for dotted module identifiers is Phase 2.
/// We do NOT push to `degraded_languages` here because no language detection
/// is meaningful for bare dotted identifiers.
fn resolve_module_path_v1(_c: &RefCandidate, _ctx: &ResolveCtx<'_>) -> Resolution {
    Resolution {
        verdict: Verdict::Unknown,
        severity: Severity::Low,
        severity_reason: SeverityReason::PolicyDefault,
        notes: None,
    }
}
/// `document_symbols` answers remembered for one [`DocSymbolMemoScope`], per (language, file).
type DocSymbolMemo =
    std::collections::HashMap<(String, std::path::PathBuf), Vec<crate::lsp::SymbolInfo>>;

thread_local! {
    static DOC_SYMBOLS: std::cell::RefCell<Option<DocSymbolMemo>> =
        const { std::cell::RefCell::new(None) };
}

/// While one of these is alive on a thread, `resolve_file_symbol` asks the language server for
/// a file's symbols once and answers every later reference into that file from memory.
///
/// An audit asks per REFERENCE, and docs cite the same file's symbols many times (a grep found
/// 629 file-and-symbol references across 259 files). Only an ANSWER is remembered: a call that
/// failed or timed out is asked again, so a server that was cold for the first reference can
/// still answer the next, exactly as before. Dropping the scope frees the memo.
pub struct DocSymbolMemoScope(());

impl DocSymbolMemoScope {
    pub fn begin() -> Self {
        DOC_SYMBOLS.with(|m| *m.borrow_mut() = Some(DocSymbolMemo::new()));
        Self(())
    }
}

impl Drop for DocSymbolMemoScope {
    fn drop(&mut self) {
        DOC_SYMBOLS.with(|m| *m.borrow_mut() = None);
    }
}

fn remembered_doc_symbols(
    key: &(String, std::path::PathBuf),
) -> Option<Vec<crate::lsp::SymbolInfo>> {
    DOC_SYMBOLS.with(|m| m.borrow().as_ref().and_then(|m| m.get(key).cloned()))
}

fn remember_doc_symbols(key: (String, std::path::PathBuf), syms: &[crate::lsp::SymbolInfo]) {
    DOC_SYMBOLS.with(|m| {
        if let Some(memo) = m.borrow_mut().as_mut() {
            memo.insert(key, syms.to_vec());
        }
    });
}

fn resolve_file_symbol(c: &RefCandidate, ctx: &ResolveCtx<'_>) -> Resolution {
    // Accept both `path::symbol` (Rust-style) and `path:symbol` (Python-style)
    // separators. Try `::` first so a trailing colon doesn't leak into the
    // path part on Rust refs like `src/foo.rs::extract_surface`.
    let (path_str, name) = c
        .raw_ref
        .rsplit_once("::")
        .or_else(|| c.raw_ref.rsplit_once(':'))
        .expect("file_symbol invariant: raw_ref must contain a `::` or `:` separator");
    if points_outside_project(path_str) {
        return outside_project();
    }
    // Same basename shorthand `resolve_file_path` and `resolve_file_line` accept:
    // a doc citing `refresh.rs::call` means the repo's one `refresh.rs`. Without
    // this the three ref kinds disagree about identical path parts.
    //
    // Parity covers BOTH outcomes, which it did not until 2026-08-17: a unique
    // basename resolves, and an ambiguous one reports `AmbiguousBasename` rather
    // than claiming the file is gone. The comment above used to assert this while
    // only the unique half was implemented — see the `else` arm below.
    let direct = ctx.repo_root.join(path_str);
    let (path, indexed_copy_only) = if direct.exists() {
        (direct, false)
    } else if let Some(resolved) = unique_basename_path(path_str, ctx) {
        (resolved, ctx.basename_index_truncated)
    } else {
        // Ambiguous is not missing. `unique_basename_path` answers "which file?" and so
        // returns None for BOTH zero matches and two-or-more — which meant this branch
        // claimed `FileMissing` for a file that exists twice. `try_basename_fallback`
        // answers "what verdict?", and is the same helper `resolve_file_path` and
        // `resolve_file_line` use to tell the two apart. Here it returns
        // `AmbiguousBasename` for a twin (a single match would already have been taken
        // above), or `Unknown`/`BasenameIndexTruncated` when the index was cut off and
        // this ref's file may sit in the un-indexed tail.
        return try_basename_fallback(path_str, ctx).unwrap_or_else(|| {
            verdict_with_drops_for_ref(
                Verdict::FileMissing,
                path_str,
                Path::new(&c.md_file),
                c.position,
                ctx,
            )
        });
    };
    let lang = detect_language(path_str);
    let Some(lsp) = ctx.lsp.clone() else {
        note_degraded(ctx, lang, DegradedCause::NoServer);
        return Resolution {
            verdict: Verdict::Unknown,
            severity: Severity::Low,
            severity_reason: SeverityReason::PolicyDefault,
            notes: None,
        };
    };
    let lang_id = lang.to_string();
    let repo_root = ctx.repo_root.to_path_buf();
    // `path` is moved into `fut` below; the AST cross-check after the await needs it too.
    let ast_path = path.clone();
    let memo_key = (lang_id.clone(), path.clone());
    // `client_within_budget` bounds cold-start latency instead of an unbounded
    // wait a hung/slow LSP could otherwise stall on (see
    // docs/issues/archive/2026-07-05-audit-doc-refs-lsp-stubbed-off.md).
    let fut = async move {
        let client = crate::lsp::client_within_budget(
            lsp,
            &lang_id,
            &repo_root,
            None,
            crate::lsp::LSP_FIRST_CALL_BUDGET,
        )
        .await?;
        client.document_symbols(&path, &lang_id).await.ok()
    };
    // `resolve_file_symbol` is called both from plain sync unit tests (no
    // ambient runtime — safe to spin a throwaway one) and from `call()`,
    // which already runs inside the server's own tokio runtime. Blocking
    // that runtime's worker thread on a second, nested `Runtime::block_on`
    // panics ("Cannot start a runtime from within a runtime") — this branch
    // was previously unreachable dead code because `ctx.lsp` was always
    // `None` in production. `block_in_place` hands the wait to a
    // Tokio-managed blocking thread instead, which requires a
    // multi-threaded runtime — true for the server's `#[tokio::main]`
    // (default flavor); the one test exercising this branch is marked
    // `#[tokio::test(flavor = "multi_thread")]` for the same reason.
    let result = match remembered_doc_symbols(&memo_key) {
        Some(syms) => Some(syms),
        None => {
            let fresh = match tokio::runtime::Handle::try_current() {
                Ok(handle) => tokio::task::block_in_place(|| handle.block_on(fut)),
                Err(_) => tokio::runtime::Runtime::new()
                    .expect("tokio runtime")
                    .block_on(fut),
            };
            if let Some(syms) = &fresh {
                remember_doc_symbols(memo_key, syms);
            }
            fresh
        }
    };
    match result {
        Some(syms) => {
            if symbol_tree_contains(&syms, name) {
                Resolution {
                    verdict: Verdict::Resolved,
                    severity: Severity::Low,
                    severity_reason: SeverityReason::PolicyDefault,
                    notes: None,
                }
            } else if ast_has_symbol(ctx.repo_root, &ast_path, name) {
                // The server ANSWERED, and tree-sitter disagrees with it — so the symbol
                // exists and the server is behind its own index. `SymbolMissing` here is
                // a false claim about the code, and it is the mechanism behind the
                // resolved <-> broken tally drift: `SymbolMissing` is the only
                // LSP-dependent verdict in the `broken` bucket, and this branch never
                // marked the scan degraded because the server was not *offline*. That is
                // also why `scan_meta.degraded` read `false` on every cold run that lost
                // 60-69 resolutions.
                // See docs/issues/archive/2026-08-06-audit-doc-refs-gate-is-nondeterministic.md
                //
                // The cause is `LspBehindIndex` precisely because the server ANSWERED
                // here. Reporting this as "offline" was the defect in
                // docs/issues/archive/2026-08-16-audit-doc-refs-calls-a-warming-lsp-offline.md.
                note_degraded(ctx, lang, DegradedCause::LspBehindIndex);
                Resolution {
                    verdict: Verdict::Unknown,
                    severity: Severity::Low,
                    severity_reason: SeverityReason::LspBehindAst,
                    notes: Some(format!(
                        "LSP returned {} symbol(s) for this file without `{name}`, but \
                         tree-sitter finds it — the server is mid-index, so the scan is \
                         degraded rather than the reference broken",
                        syms.len()
                    )),
                }
            } else if indexed_copy_only {
                // Absent from the one copy we could see; the doc may cite a twin in the
                // un-indexed tail. See `indexed_copy_unproven`.
                indexed_copy_unproven(&ast_path, ctx)
            } else {
                verdict_with_drops(
                    Verdict::SymbolMissing,
                    Path::new(&c.md_file),
                    ctx.memory_globs,
                )
            }
        }
        None => {
            // `client_within_budget` gave up, or `document_symbols` errored. A cold
            // start looks exactly like a hung server from here, so neither is claimed.
            note_degraded(ctx, lang, DegradedCause::NoAnswerWithinBudget);
            Resolution {
                verdict: Verdict::Unknown,
                severity: Severity::Low,
                severity_reason: SeverityReason::PolicyDefault,
                notes: None,
            }
        }
    }
}

fn detect_language(path: &str) -> &'static str {
    match path.rsplit_once('.').map(|(_, ext)| ext) {
        Some("rs") => "rust",
        Some("py") => "python",
        Some("ts") => "typescript",
        Some("kt") => "kotlin",
        Some("java") => "java",
        Some("go") => "go",
        _ => "unknown",
    }
}
/// Record that `lang`'s resolutions were incomplete, and why.
///
/// `"unknown"` is deliberately excluded. `detect_language` above maps six
/// extensions; every other path part in a `file_symbol` ref — a `.sh`, `.toml`,
/// `.md` — comes back `"unknown"`, and there is no server for it to begin with.
/// Counting that as degradation made `scan_meta.degraded` **true on every run**,
/// including all fifteen green CI jobs, which left the flag carrying no
/// information: a saturated signal cannot distinguish anything.
///
/// The flag's job is to tell a caller *"my coverage was incomplete because a server
/// I expected was missing"*. A file that has no server by design is not that, and
/// conflating the two is what made a proposed fix — gate on `degraded` — unusable,
/// since it would have failed every run ever.
///
/// `cause` is required rather than defaulted: the caller is the only place that knows
/// which of the three happened, and the whole defect being fixed here came from a
/// surface that had thrown that distinction away.
///
/// See `docs/issues/archive/2026-08-06-audit-doc-refs-gate-is-nondeterministic.md`.
fn note_degraded(ctx: &ResolveCtx<'_>, lang: &str, cause: DegradedCause) {
    if lang != "unknown" {
        ctx.degraded_languages
            .borrow_mut()
            .push((lang.to_string(), cause));
    }
}

fn verdict_with_drops(
    verdict: Verdict,
    md_file: &Path,
    memory_globs: &[globset::Glob],
) -> Resolution {
    let base = severity::default_severity(verdict);
    let (sev, reason) = severity::apply_drops(verdict, md_file, base, memory_globs);
    Resolution {
        verdict,
        severity: sev,
        severity_reason: reason,
        notes: None,
    }
}
/// How much a ref vouches for being a *repo-relative* path, which is what a
/// `missing` verdict actually claims.
///
/// Two independent ways to be a guess:
/// 1. **No separator at all** — the token earned `FilePath` from a known
///    extension alone. `RELEASES.md` in an ADR about an upstream repository.
/// 2. **A root segment absent from the repo** — the token is almost certainly
///    relative to something else. `librarian/catalog.db` is a suffix of
///    `dirs::data_local_dir()`; there is no `librarian/` at the repo root.
///    Meanwhile `docs/issues/x.md` has a real `docs/`, so it is judged strictly
///    and a miss there is genuine drift.
fn path_evidence(raw_ref: &str, ctx: &ResolveCtx<'_>) -> severity::PathEvidence {
    let Some((root, _)) = raw_ref.split_once('/') else {
        return severity::PathEvidence::Inferred;
    };
    if ctx.repo_root.join(root).exists() {
        severity::PathEvidence::Structural
    } else {
        severity::PathEvidence::Inferred
    }
}

/// `verdict_with_drops`, then cap the band for each reason the ref's absence is
/// weaker evidence than plain drift.
///
/// Three independent caps apply, in order of how much they narrow:
/// 1. the path classification was inferred, not structural (`cap_inferred_path`);
/// 2. the ref sits in a code block, so it is a transcript (`cap_code_block`);
/// 3. the path is gitignored, so absence is its normal state
///    (`cap_gitignored_path`).
///
/// Used only on the two path-classification paths (`file_path`, `file_line`).
/// A markdown link target is deliberately NOT routed through here: `[x](y.md)`
/// is explicit author intent to point at a local file, so a missing link target
/// stays `high` even without a slash — with one exception, in `resolve_link`: when the
/// basename index was truncated, the miss is `Unknown` and capped at `med` (it was
/// never proven absent, but it must stay visible under `--fail-on med`).
fn verdict_with_drops_for_ref(
    verdict: Verdict,
    raw_ref: &str,
    md_file: &Path,
    position: super::RefPosition,
    ctx: &ResolveCtx<'_>,
) -> Resolution {
    let base = severity::default_severity(verdict);
    let (sev, reason) = severity::apply_drops(verdict, md_file, base, ctx.memory_globs);
    let (sev, reason) =
        severity::cap_inferred_path(verdict, path_evidence(raw_ref, ctx), sev, reason);
    let (sev, reason) = severity::cap_code_block(verdict, position, sev, reason);
    let (sev, reason) =
        severity::cap_gitignored_path(verdict, is_gitignored(raw_ref, ctx), sev, reason);
    Resolution {
        verdict,
        severity: sev,
        severity_reason: reason,
        notes: None,
    }
}

/// Whether a ref's path part points outside the active project.
///
/// `Path::join` resolves an absolute argument by *discarding* the base
/// (`/repo`.join(`/etc/passwd`) == `/etc/passwd`) and never normalises `..`, so
/// an unguarded `repo_root.join(path_str).exists()` stats the real filesystem
/// outside the project. `resolve_file_path` has always rejected these shapes;
/// `file_line` and `file_symbol` split off only the path part and did not, so a
/// doc citing `/etc/passwd:12` came back `Resolved` — range-checked against the
/// host's real file.
fn points_outside_project(path_str: &str) -> bool {
    let p = Path::new(path_str);
    p.is_absolute()
        || p.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
}

/// The shared verdict for a ref whose target lies outside the active project.
/// Not a miss — the audit simply has no authority over it.
fn outside_project() -> Resolution {
    Resolution {
        verdict: Verdict::Unknown,
        severity: Severity::Low,
        severity_reason: SeverityReason::PolicyDefault,
        notes: Some("path outside active project; scope=umbrella required".to_string()),
    }
}

/// Whether `raw_ref` names a location git will never track.
///
/// Two questions get conflated here and must not be: *does a `.gitignore` rule match
/// this path*, and *would git ever track it*. They differ because **gitignore has no
/// effect on paths already in the index**. This repo is the counterexample that found
/// the bug: `/.github/` was ignored to suppress one generated Copilot file while five
/// files beneath it stayed tracked, including both CI workflows. Treating those as
/// untracked dropped a missing-workflow ref from `high` to `med` — under the
/// `fail_on: high` gate, and so invisible to it.
///
/// A rule naming the path *itself* is therefore decisive; a rule that reaches the path
/// only through a parent directory defers to whether that directory holds tracked
/// files.
fn is_gitignored(raw_ref: &str, ctx: &ResolveCtx<'_>) -> bool {
    // The escape guard is load-bearing, not defensive: `matched_path_or_any_parents`
    // *panics* on a path outside its root. Callers now reject those refs earlier,
    // but this function must stay safe on its own — a panic here aborts the whole
    // audit process, which is how it was found.
    if points_outside_project(raw_ref) {
        return false;
    }

    // Docs name a directory with a trailing slash (`.claude/worktrees/`), and so do
    // gitignore's own directory rules — but the matcher reads the final path
    // component, and a trailing separator leaves that component empty, so nothing
    // matches. Every such ref silently escaped this cap. Strip it first: `foo/` and
    // `foo` denote the same path.
    let cleaned = raw_ref.trim_end_matches('/');
    if cleaned.is_empty() {
        return false;
    }

    // `.git/` is not in `.gitignore` — git excludes its own directory structurally,
    // so no pattern mentions it and the matcher cannot know. It is nonetheless the
    // clearest possible case of untracked state whose shape depends on repo
    // history: `.git/worktrees/` exists only once a worktree has been added, which
    // is exactly why a doc describing worktrees resolved locally and not in CI.
    if cleaned == ".git" || cleaned.starts_with(".git/") {
        return true;
    }

    let Some(gi) = ctx.gitignore.as_ref() else {
        return false;
    };
    let abs = ctx.repo_root.join(cleaned);

    // A rule naming this path itself settles it: `/target`, `/.mcp.json` and
    // `.codescout/private-memories/` are refused on their own account, and nothing
    // can be tracked under a name git rejects outright. Both forms are tried because
    // the ref does not exist, so there is nothing to stat and therefore no way to
    // know whether it would have been a file or a directory.
    if gi.matcher.matched(&abs, false).is_ignore() || gi.matcher.matched(&abs, true).is_ignore() {
        return true;
    }

    // Nothing named it directly, so only a parent-directory rule can still reach it.
    if !gi
        .matcher
        .matched_path_or_any_parents(&abs, false)
        .is_ignore()
        && !gi
            .matcher
            .matched_path_or_any_parents(&abs, true)
            .is_ignore()
    {
        return false;
    }

    // A parent rule matched. That decides the question only if the parent holds no
    // tracked files; otherwise git demonstrably tracks things there and a missing ref
    // is a real defect, not normal absence.
    //
    // The *immediate* parent, never any ancestor. `.codescout/` holds tracked files
    // while `.codescout/private-memories/` holds none, so walking ancestors would
    // find the tracked `.codescout/` and stop capping private-memories refs — undoing
    // the CI-vs-local fix this cap was built for.
    let parent = cleaned.rsplit_once('/').map_or("", |(p, _)| p);
    !gi.tracked_dirs.contains(parent)
}

fn slugify(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter_map(|c| match c {
            'a'..='z' | '0'..='9' => Some(c),
            ' ' | '-' | '_' => Some('-'),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::tools::audit_doc_refs::{RefKind, RefPosition};
    use tempfile::TempDir;

    fn cand(raw: &str, md: &str, kind: RefKind) -> RefCandidate {
        RefCandidate {
            md_file: md.to_string(),
            md_line: 1,
            raw_ref: raw.to_string(),
            ref_kind: kind,
            position: RefPosition::InlineSpan,
        }
    }

    fn ctx<'a>(root: &'a Path, globs: &'a [globset::Glob]) -> ResolveCtx<'a> {
        ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: root,
            memory_globs: globs,
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: std::collections::HashMap::new(),
            basename_index_truncated: false,
            gitignore: None,
        }
    }

    #[test]
    fn resolver_resolved_for_existing_path() {
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("foo.py"), "x = 1\n").unwrap();
        let r = resolve_ref(
            &cand("foo.py", "docs/spec.md", RefKind::FilePath),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::Resolved);
    }

    #[test]
    fn resolver_missing_for_absent_path() {
        let tmp = TempDir::new().unwrap();
        // A real `src/` with the file absent: the ref is structural AND
        // rooted in the repo, so this is the gating band. The bare-name and
        // absent-root variants are capped — see
        // `resolver_still_missing_when_basename_not_in_index` and
        // `resolver_ref_with_absent_root_segment_is_capped`.
        std::fs::create_dir_all(tmp.path().join("src")).unwrap();
        let r = resolve_ref(
            &cand("src/gone.py", "docs/spec.md", RefKind::FilePath),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::Missing);
        assert_eq!(r.severity, Severity::High);
        assert_eq!(r.severity_reason.as_str(), "policy_default");
    }
    /// A ref inside a code block is a transcript — a command the reader runs, a
    /// payload they send — so `high`, the gating band, is the wrong report for it.
    /// The pair is the point: identical ref, identical absent target, only the
    /// position differs.
    #[test]
    fn resolver_caps_a_missing_path_cited_inside_a_code_block() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("src")).unwrap();
        let at = |position| RefCandidate {
            md_file: "docs/manual/src/concepts/guide.md".to_string(),
            md_line: 1,
            raw_ref: "src/services/auth.rs".to_string(),
            ref_kind: RefKind::FilePath,
            position,
        };

        let in_block = resolve_ref(&at(RefPosition::FencedBlock), &ctx(tmp.path(), &[]));
        assert_eq!(in_block.verdict, Verdict::Missing);
        assert_eq!(in_block.severity, Severity::Med);
        assert_eq!(in_block.severity_reason.as_str(), "code_block");

        // Over-match guard: the same ref written in prose is a citation, and still
        // gates. Without this the cap could swallow every finding and look correct.
        let in_prose = resolve_ref(&at(RefPosition::InlineSpan), &ctx(tmp.path(), &[]));
        assert_eq!(in_prose.severity, Severity::High);
        assert_eq!(in_prose.severity_reason.as_str(), "policy_default");
    }

    /// A gitignored path is *expected* absent, so its absence is not drift. Both
    /// rule shapes are covered: a rule naming the file, and a directory rule whose
    /// match lands on the ref's parent rather than the ref itself.
    #[test]
    fn resolver_caps_missing_paths_that_gitignore_declares_generated_or_local() {
        let tmp = TempDir::new().unwrap();
        // The root segments exist — as they do in the real repo — so these refs are
        // `Structural` and reach the gating band before this cap sees them.
        // Otherwise `cap_inferred_path` would fire first and the assertion on
        // `severity_reason` would silently be testing the wrong cap.
        std::fs::create_dir_all(tmp.path().join(".codescout")).unwrap();
        std::fs::create_dir_all(tmp.path().join(".worktrees")).unwrap();
        std::fs::create_dir_all(tmp.path().join("src")).unwrap();
        std::fs::write(
            tmp.path().join(".gitignore"),
            "/.codescout/embeddings.db\n/.worktrees/\n",
        )
        .unwrap();

        let gi = {
            let mut b = ignore::gitignore::GitignoreBuilder::new(tmp.path());
            assert!(b.add(tmp.path().join(".gitignore")).is_none());
            b.build().unwrap()
        };
        let globs: [globset::Glob; 0] = [];
        let ctx_gi = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &globs,
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: std::collections::HashMap::new(),
            basename_index_truncated: false,
            gitignore: Some(TrackedIgnore {
                matcher: gi,
                // Empty = unknown, so the matcher alone decides — the behaviour these
                // cases were written against.
                tracked_dirs: Default::default(),
            }),
        };

        for raw in [".codescout/embeddings.db", ".worktrees/my-feature"] {
            let r = resolve_ref(
                &cand(raw, "docs/manual/src/concepts/x.md", RefKind::FilePath),
                &ctx_gi,
            );
            assert_eq!(r.severity, Severity::Med, "{raw} should not gate");
            assert_eq!(r.severity_reason.as_str(), "gitignored_path", "{raw}");
        }

        // Over-match guard: a tracked path that is genuinely gone still gates, in
        // the same doc, under the same gitignore.
        let tracked = resolve_ref(
            &cand(
                "src/gone.rs",
                "docs/manual/src/concepts/x.md",
                RefKind::FilePath,
            ),
            &ctx_gi,
        );
        assert_eq!(tracked.severity, Severity::High);
        assert_eq!(tracked.severity_reason.as_str(), "policy_default");
    }
    /// Docs name a *directory* with a trailing slash — `.claude/worktrees/`,
    /// `.codescout/private-memories/` — and gitignore's own directory rules are
    /// written the same way. Both forms must reach the same verdict, or the cap
    /// silently misses exactly the refs it exists for.
    ///
    /// This is the CI-vs-local skew that a green local gate hid: those directories
    /// exist in a working checkout, so the refs resolved and produced no finding at
    /// all locally, while a fresh clone has neither and reported them `high`.
    #[test]
    fn resolver_caps_a_gitignored_directory_ref_written_with_a_trailing_slash() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".claude")).unwrap();
        std::fs::create_dir_all(tmp.path().join(".codescout")).unwrap();
        // A real checkout always has `.git`, so the root segment exists and these
        // refs reach the gating band as `Structural`. Without it `cap_inferred_path`
        // fires first and the assertion would be reading the wrong cap.
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        std::fs::write(
            tmp.path().join(".gitignore"),
            "/.claude/*\n!/.claude/skills/\n.codescout/private-memories/\n",
        )
        .unwrap();
        let gi = {
            let mut b = ignore::gitignore::GitignoreBuilder::new(tmp.path());
            assert!(b.add(tmp.path().join(".gitignore")).is_none());
            b.build().unwrap()
        };
        let globs: [globset::Glob; 0] = [];
        let ctx_gi = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &globs,
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: std::collections::HashMap::new(),
            basename_index_truncated: false,
            gitignore: Some(TrackedIgnore {
                matcher: gi,
                // Empty = unknown, so the matcher alone decides — the behaviour these
                // cases were written against.
                tracked_dirs: Default::default(),
            }),
        };

        for raw in [
            ".claude/worktrees/",
            ".claude/worktrees",
            ".codescout/private-memories/",
            ".codescout/private-memories",
            // `.git/` is never in `.gitignore` — git excludes its own directory
            // structurally — yet `.git/worktrees/` exists only once a worktree has been
            // added, which is why the docs describing worktrees passed locally and
            // failed on a fresh clone.
            ".git/worktrees/",
            ".git/worktrees",
        ] {
            let r = resolve_ref(
                &cand(
                    raw,
                    "docs/manual/src/concepts/worktrees.md",
                    RefKind::FilePath,
                ),
                &ctx_gi,
            );
            assert_eq!(r.severity, Severity::Med, "{raw} should not gate");
            assert_eq!(r.severity_reason.as_str(), "gitignored_path", "{raw}");
        }
    }

    /// `.gitignore` cannot answer "would git ever track this" by itself, because it has
    /// no effect on paths already in the index. `/.github/` is ignored in this repo —
    /// added to suppress one generated Copilot file — while five files beneath it are
    /// tracked, including both CI workflows. A doc citing a *deleted* workflow was
    /// therefore capped to `med` and slipped under the `fail_on: high` gate.
    ///
    /// The three refs below are the whole decision tree: parent rule + tracked parent,
    /// own-path rule + tracked parent, parent rule + untracked parent.
    #[test]
    fn resolver_still_gates_a_missing_path_under_a_tracked_but_ignored_directory() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".github/workflows")).unwrap();
        std::fs::create_dir_all(tmp.path().join(".codescout/private-memories")).unwrap();
        // A real checkout always has `.git`, so the root segment exists and these refs
        // reach the gating band as `Structural`. Without it `cap_inferred_path` fires
        // first and the assertions would be reading the wrong cap.
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        std::fs::write(
            tmp.path().join(".gitignore"),
            "/.github/\n/.github/workflows/generated.yml\n.codescout/private-memories/\n",
        )
        .unwrap();
        let gi = {
            let mut b = ignore::gitignore::GitignoreBuilder::new(tmp.path());
            assert!(b.add(tmp.path().join(".gitignore")).is_none());
            b.build().unwrap()
        };
        let globs: [globset::Glob; 0] = [];
        let ctx_gi = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &globs,
            lsp: None,
            degraded_languages: std::cell::RefCell::new(Vec::new()),
            basename_index: std::collections::HashMap::new(),
            basename_index_truncated: false,
            gitignore: Some(TrackedIgnore {
                matcher: gi,
                // What `build_tracked_dirs` derives from an index that holds
                // `.github/workflows/ci.yml`: the directory, its ancestor, and the
                // root.
                tracked_dirs: [".github/workflows", ".github", ""]
                    .into_iter()
                    .map(String::from)
                    .collect(),
            }),
        };

        // The bug. Ignored only via the parent `/.github/`, but that parent tracks
        // files, so a missing workflow is a real defect and must keep gating.
        let missing_workflow = resolve_ref(
            &cand(
                ".github/workflows/gone.yml",
                "docs/manual/src/x.md",
                RefKind::FilePath,
            ),
            &ctx_gi,
        );
        assert_eq!(missing_workflow.severity, Severity::High);
        assert_eq!(missing_workflow.severity_reason.as_str(), "policy_default");

        for raw in [
            // Named by a rule directly, *and* its parent is tracked. The own-path check
            // has to be consulted before the parent check or this stops capping.
            ".github/workflows/generated.yml",
            // Parent rule, parent tracks nothing: still capped. This is the guard
            // against widening the lookup from the immediate parent to any ancestor —
            // `""` (the repo root) is in the set whenever anything is tracked at all,
            // so an ancestor walk would degenerate into never capping anything.
            ".codescout/private-memories/notes.md",
        ] {
            let r = resolve_ref(
                &cand(raw, "docs/manual/src/x.md", RefKind::FilePath),
                &ctx_gi,
            );
            assert_eq!(r.severity, Severity::Med, "{raw} should stay capped");
            assert_eq!(r.severity_reason.as_str(), "gitignored_path", "{raw}");
        }
    }

    /// `ignore`'s `matched_path_or_any_parents` panics — not errors — when handed a
    /// path outside its root, and two ref shapes reach it that way: an absolute path
    /// (which `Path::join` resolves by *discarding* the base) and one containing
    /// `..`. `resolve_file_path` rejects both early, but `file_line` and
    /// `file_symbol` split off only the path part and pass it straight through, so
    /// the first real run aborted the whole audit with SIGABRT.
    #[test]
    fn resolver_does_not_abort_on_a_ref_that_escapes_the_repo_root() {
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join(".gitignore"), "/.worktrees/\n").unwrap();
        let gi = {
            let mut b = ignore::gitignore::GitignoreBuilder::new(tmp.path());
            assert!(b.add(tmp.path().join(".gitignore")).is_none());
            b.build().unwrap()
        };
        let globs: [globset::Glob; 0] = [];
        let ctx_gi = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &globs,
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: std::collections::HashMap::new(),
            basename_index_truncated: false,
            gitignore: Some(TrackedIgnore {
                matcher: gi,
                // Empty = unknown, so the matcher alone decides — the behaviour these
                // cases were written against.
                tracked_dirs: Default::default(),
            }),
        };

        // Each of these aborted the process before the escape guard. `/etc/passwd:12`
        // additionally came back `Resolved` — range-checked against the host's real
        // file — because `file_line` never had the outside-project guard that
        // `file_path` did.
        for raw in [
            "/etc/passwd:12",
            "../outside/thing.rs:3",
            "/absolute/file.rs",
            "../../climb.rs",
            "docs/../../escape.rs",
        ] {
            let kind = if raw.contains(':') {
                RefKind::FileLine
            } else {
                RefKind::FilePath
            };
            let r = resolve_ref(&cand(raw, "docs/spec.md", kind), &ctx_gi);
            assert_eq!(r.verdict, Verdict::Unknown, "{raw} is out of scope");
            assert_eq!(r.severity, Severity::Low, "{raw}");
        }

        // Over-match guard: an ordinary in-project ref is unaffected by the escape
        // check — it still reaches the real resolution path and reports a miss.
        let inside = resolve_ref(
            &cand("docs/spec.md", "docs/x.md", RefKind::FilePath),
            &ctx_gi,
        );
        assert_eq!(inside.verdict, Verdict::Missing);
    }

    #[test]
    fn resolver_line_oob_for_short_file() {
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("foo.py"), "a\nb\nc\n").unwrap();
        let r = resolve_ref(
            &cand("foo.py:99", "docs/spec.md", RefKind::FileLine),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::LineOob);
        assert_eq!(r.severity, Severity::Med);
    }

    #[test]
    fn resolver_external_for_https_link() {
        let tmp = TempDir::new().unwrap();
        let r = resolve_ref(
            &cand("https://example.com", "docs/spec.md", RefKind::Link),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::External);
    }
    #[test]
    fn severity_drops_one_level_in_archive() {
        let tmp = TempDir::new().unwrap();
        let r = resolve_ref(
            &cand("gone.py", "docs/archive/old.md", RefKind::FilePath),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::Missing);
        assert_eq!(r.severity, Severity::Low);
        assert_eq!(r.severity_reason.as_str(), "archive_drop");
    }
    /// The project archives in place, so `archive/` appears at several depths.
    /// Keying the drop on the literal `docs/archive/` left retired session logs and
    /// superseded plans gating at full severity — documents nobody is asked to
    /// trust, blocking CI on references they were correct to make.
    #[test]
    fn severity_drops_one_level_in_any_archive_directory() {
        let tmp = TempDir::new().unwrap();
        // A structural ref rooted in an existing directory, so the band reaching
        // `apply_drops` is `high` and these assertions read the archive rule rather
        // than `cap_inferred_path`.
        std::fs::create_dir_all(tmp.path().join("src")).unwrap();
        let missing = "src/gone.rs";

        for md in [
            "docs/trackers/archive/old-session-log.md",
            "docs/plans/archive/2026-03-20-superseded.md",
            "docs/superpowers/plans/archive/older.md",
        ] {
            let r = resolve_ref(&cand(missing, md, RefKind::FilePath), &ctx(tmp.path(), &[]));
            assert_eq!(r.severity, Severity::Med, "{md}");
            assert_eq!(r.severity_reason.as_str(), "archive_drop", "{md}");
        }

        // Over-match guard: a path merely *containing* the word is not an archive
        // directory, and a live reference doc keeps gating. (A live tracker is no
        // longer the example here — trackers now take `historical_drop`; see
        // `severity_drops_one_level_for_dated_record_directories_only`.)
        for md in [
            "docs/manual/src/concepts/archived-artifacts.md",
            "docs/conventions/test-env-isolation.md",
        ] {
            let r = resolve_ref(&cand(missing, md, RefKind::FilePath), &ctx(tmp.path(), &[]));
            assert_eq!(r.severity, Severity::High, "{md}");
            assert_eq!(r.severity_reason.as_str(), "policy_default", "{md}");
        }
    }
    /// Dated ledgers report below the gate; what a reader acts on now does not.
    /// The two halves are asserted together because the value of this rule is
    /// entirely in where its boundary falls — a version that dropped everything
    /// under `docs/` would pass the first loop and be useless.
    #[test]
    fn severity_drops_one_level_for_dated_record_directories_only() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("src")).unwrap();
        let missing = "src/gone.rs";

        for md in [
            "docs/plans/2026-04-22-refactoring-plan.md",
            "docs/reviews/2026-04-24/phase-2-tools.md",
            "docs/research/2026-04-03-embedding-model-benchmark.md",
            "docs/usage-reports/2026-07-01-usage-analysis.md",
            "docs/superpowers/plans/2026-02-28-lsp-mock-impl.md",
            "docs/spikes/something.md",
            "docs/trackers/bug-fix-session-log.md",
            // The root-level form of the same thing — a dated review, which the
            // librarian's own classifier patterns already name as `docs/review-*.md`.
            "docs/review-2026-03-05.md",
        ] {
            let r = resolve_ref(&cand(missing, md, RefKind::FilePath), &ctx(tmp.path(), &[]));
            assert_eq!(r.severity, Severity::Med, "{md} should not gate");
            assert_eq!(r.severity_reason.as_str(), "historical_drop", "{md}");
        }

        // The boundary. Every one of these is read to decide what to do *now*, so a
        // stale reference in it costs the reader something the gate exists to prevent.
        for md in [
            "docs/manual/src/concepts/tool-selection.md",
            "docs/ROADMAP.md",
            "CLAUDE.md",
            "README.md",
            "docs/architecture/companion-plugin.md",
            "docs/conventions/test-env-isolation.md",
            "docs/evals/reconnaissance-output.md",
            "docs/templates/session-log.md",
            // Not a dated review: the `review-` prefix is what the rule keys on, and
            // a guide that merely mentions reviewing must keep gating.
            "docs/reviewing-guide.md",
        ] {
            let r = resolve_ref(&cand(missing, md, RefKind::FilePath), &ctx(tmp.path(), &[]));
            assert_eq!(r.severity, Severity::High, "{md} must keep gating");
            assert_eq!(r.severity_reason.as_str(), "policy_default", "{md}");
        }
    }

    #[test]
    fn severity_drops_two_levels_in_memory() {
        let tmp = TempDir::new().unwrap();
        let globs: Vec<_> = crate::librarian::tools::audit_doc_refs::severity::DEFAULT_MEMORY_GLOBS
            .iter()
            .map(|g| globset::Glob::new(g).unwrap())
            .collect();
        let r = resolve_ref(
            &cand("gone.py", ".buddy/memory/foo.md", RefKind::FilePath),
            &ctx(tmp.path(), &globs),
        );
        assert_eq!(r.severity, Severity::Low);
        assert_eq!(r.severity_reason.as_str(), "memory_drop");
    }

    #[test]
    fn severity_reason_populated_for_every_finding() {
        let tmp = TempDir::new().unwrap();
        // FilePath: plain path raw ref
        let r = resolve_ref(
            &cand("gone.py", "docs/spec.md", RefKind::FilePath),
            &ctx(tmp.path(), &[]),
        );
        assert!(
            !r.severity_reason.as_str().is_empty(),
            "FilePath severity_reason empty"
        );
        // FileLine: must have a colon-separated line number to satisfy the resolver invariant
        let r = resolve_ref(
            &cand("gone.py:1", "docs/spec.md", RefKind::FileLine),
            &ctx(tmp.path(), &[]),
        );
        assert!(
            !r.severity_reason.as_str().is_empty(),
            "FileLine severity_reason empty"
        );
        // Link: external URL
        let r = resolve_ref(
            &cand("https://example.com/gone", "docs/spec.md", RefKind::Link),
            &ctx(tmp.path(), &[]),
        );
        assert!(
            !r.severity_reason.as_str().is_empty(),
            "Link severity_reason empty"
        );
    }
    /// `high` gates CI, so the band must be reserved for verdicts that are
    /// deterministic on an unchanged tree. This pins the split, because nothing did:
    /// `SymbolMissing` sat at `high` untested, and it is the one verdict computed from
    /// an LSP response rather than from the filesystem.
    ///
    /// `resolve_file_symbol` returns `SymbolMissing` when the server answers and the
    /// symbol is absent, and `Unknown` when the server does not answer. With
    /// `SymbolMissing` at `high` those two straddled the gate, so one unanswered
    /// request flipped the exit code — observed twice as a count moving up and back
    /// down on an identical tree.
    #[test]
    fn default_severity_gates_only_on_deterministic_filesystem_verdicts() {
        use crate::librarian::tools::audit_doc_refs::severity::default_severity;

        // Deterministic facts about a store we can interrogate: same answer on every
        // run. `ArtifactMissing` is the catalog's half of that — see the note on
        // `default_severity` for why a catalog fact is as stable as a filesystem one.
        for v in [
            Verdict::Missing,
            Verdict::FileMissing,
            Verdict::ArtifactMissing,
        ] {
            assert_eq!(default_severity(v), Severity::High, "{v:?} should gate");
        }

        // Everything else reports without gating. `SymbolMissing` is the load-bearing
        // entry: it is a real drift signal, and it is still reported — at `med`.
        for v in [
            Verdict::SymbolMissing,
            Verdict::AnchorMissing,
            Verdict::LineOob,
            Verdict::AmbiguousBasename,
        ] {
            assert_eq!(default_severity(v), Severity::Med, "{v:?} must not gate");
        }

        for v in [
            Verdict::Unknown,
            Verdict::ResolvedBasename,
            Verdict::Resolved,
            Verdict::External,
        ] {
            assert_eq!(default_severity(v), Severity::Low, "{v:?}");
        }
    }

    // ── Task 8: LSP-backed FileSymbol tests ──────────────────────────────────

    #[test]
    fn resolver_symbol_missing_for_renamed_symbol() {
        use crate::lsp::mock::{MockLspClient, MockLspProvider};
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("foo.rs"), "pub fn bar() {}\n").unwrap();
        // MockLspClient::new() returns Ok(vec![]) for any document_symbols call.
        let lsp = MockLspProvider::with_client(MockLspClient::new());
        let c = cand("foo.rs:renamed_baz", "docs/spec.md", RefKind::FileSymbol);
        let r = resolve_ref(
            &c,
            &ResolveCtx {
                live_artifact_ids: None,
                legacy_id_lint: false,
                repo_root: tmp.path(),
                memory_globs: &[],
                lsp: Some(lsp),
                degraded_languages: Default::default(),
                basename_index: std::collections::HashMap::new(),
                basename_index_truncated: false,
                gitignore: None,
            },
        );
        assert_eq!(r.verdict, Verdict::SymbolMissing);
    }

    #[test]
    fn resolver_unknown_when_lsp_offline() {
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("foo.rs"), "pub fn bar() {}\n").unwrap();
        let c = cand("foo.rs:bar", "docs/spec.md", RefKind::FileSymbol);
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: std::collections::HashMap::new(),
            basename_index_truncated: false,
            gitignore: None,
        };
        let r = resolve_ref(&c, &ctx);
        assert_eq!(r.verdict, Verdict::Unknown);
        // `NoServer` is the one cause for which "offline" was ever an honest word — no
        // LSP is wired at all here. Pinning the cause, not just the language, is what
        // keeps this distinguishable from the two live-server cases.
        assert_eq!(
            &*ctx.degraded_languages.borrow(),
            &[("rust".to_string(), DegradedCause::NoServer)],
            "no LSP wired at all is `NoServer`"
        );
    }
    /// A path part with no LSP mapping is **out of scope**, not degraded coverage.
    /// Recording it made `scan_meta.degraded` true on every run — including all fifteen
    /// green CI jobs — which left the flag unable to distinguish anything, and made
    /// "gate on `degraded`" an unusable proposal. The sibling test above pins the other
    /// half: a language that *does* have a server still marks the scan degraded.
    #[test]
    fn resolver_does_not_mark_scan_degraded_for_a_language_with_no_server_by_design() {
        let tmp = TempDir::new().unwrap();
        // Extensions outside detect_language's six. There is no server for any of them,
        // so their absence is not a coverage gap.
        for (file, refstr) in [
            ("deploy.sh", "deploy.sh:main"),
            ("Cargo.toml", "Cargo.toml:package"),
            ("notes.md", "notes.md:Summary"),
        ] {
            std::fs::write(tmp.path().join(file), "x\n").unwrap();
            let ctx = ResolveCtx {
                live_artifact_ids: None,
                legacy_id_lint: false,
                repo_root: tmp.path(),
                memory_globs: &[],
                lsp: None,
                degraded_languages: Default::default(),
                basename_index: std::collections::HashMap::new(),
                basename_index_truncated: false,
                gitignore: None,
            };
            let r = resolve_ref(&cand(refstr, "docs/spec.md", RefKind::FileSymbol), &ctx);
            assert_eq!(r.verdict, Verdict::Unknown, "{refstr}");
            assert!(
                ctx.degraded_languages.borrow().is_empty(),
                "{refstr} must not mark the scan degraded; got {:?}",
                ctx.degraded_languages.borrow()
            );
        }
    }

    /// A lagging LSP must not produce a false `SymbolMissing`.
    ///
    /// This test previously asserted the OPPOSITE, as `resolver_prefers_disk_truth_on_lsp_lag`,
    /// and its own name was the argument against it: disk truth here is that `bar` EXISTS, so
    /// reporting it missing is the opposite of preferring disk truth. The old comment read *"the
    /// LSP responded (not offline), so an empty symbol list means the symbol genuinely isn't
    /// there"* — false during warm-up, and the mechanism behind the resolved <-> broken tally
    /// drift in docs/issues/archive/2026-08-06-audit-doc-refs-gate-is-nondeterministic.md. Inverted by
    /// decision 2026-08-07.
    #[test]
    fn resolver_defers_to_the_ast_when_the_lsp_lags_behind_disk() {
        use crate::lsp::mock::{MockLspClient, MockLspProvider};
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("foo.rs"), "pub fn bar() {}\n").unwrap();
        // The LSP answers (it is NOT offline) but returns no symbols — a server mid-index.
        let lsp = MockLspProvider::with_client(MockLspClient::new());
        let c = cand("foo.rs:bar", "docs/spec.md", RefKind::FileSymbol);
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: Some(lsp),
            degraded_languages: Default::default(),
            basename_index: std::collections::HashMap::new(),
            basename_index_truncated: false,
            gitignore: None,
        };
        let r = resolve_ref(&c, &ctx);

        // tree-sitter finds `bar`, so the server is behind its own index and the reference is
        // fine. `Unknown` says "no opinion"; `SymbolMissing` would be a false claim about the
        // code AND would land in the `broken` bucket, which is what made the tally drift.
        assert_eq!(
            r.verdict,
            Verdict::Unknown,
            "LSP returned nothing but the AST has `bar` — must not report it missing"
        );
        // The other half, and the one that matters more: this branch used to leave the scan
        // looking clean, because the server was not *offline*. A caller then could not tell an
        // incomplete scan from a complete one — `degraded` read false on every cold run.
        assert_eq!(
            &*ctx.degraded_languages.borrow(),
            &[("rust".to_string(), DegradedCause::LspBehindIndex)],
            "an LSP lagging behind the AST must mark the scan degraded"
        );
        // And it must be recorded as `LspBehindIndex` specifically, because the server
        // ANSWERED on this path. Calling it offline is the defect in
        // docs/issues/archive/2026-08-16-audit-doc-refs-calls-a-warming-lsp-offline.md: a reader
        // took that word literally and discarded a scan whose numbers were sound.
        assert_eq!(
            ctx.degraded_languages.borrow()[0].1.as_str(),
            "lsp_behind_index",
            "a server that answered must never be reported as offline"
        );
        assert!(
            r.notes
                .as_deref()
                .unwrap_or_default()
                .contains("tree-sitter"),
            "the note should say why this is Unknown rather than missing; got {:?}",
            r.notes
        );
    }

    /// The complement, so the change above cannot be read as "never report a missing symbol":
    /// when the AST agrees with the LSP that the name is absent, it really is absent. Without
    /// this, deleting the `symbol_tree_contains` check inside `ast_has_symbol` — making it
    /// return `true` unconditionally — would leave the suite green while the audit stopped
    /// reporting stale symbol refs entirely.
    #[test]
    fn resolver_still_reports_symbol_missing_when_the_ast_agrees() {
        use crate::lsp::mock::{MockLspClient, MockLspProvider};
        let tmp = TempDir::new().unwrap();
        // `bar` is genuinely NOT in this file — only `baz` is.
        std::fs::write(tmp.path().join("foo.rs"), "pub fn baz() {}\n").unwrap();
        let lsp = MockLspProvider::with_client(MockLspClient::new());
        let c = cand("foo.rs:bar", "docs/spec.md", RefKind::FileSymbol);
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: Some(lsp),
            degraded_languages: Default::default(),
            basename_index: std::collections::HashMap::new(),
            basename_index_truncated: false,
            gitignore: None,
        };
        let r = resolve_ref(&c, &ctx);
        assert_eq!(
            r.verdict,
            Verdict::SymbolMissing,
            "both sources agree `bar` is absent — real drift, and it must still be reported"
        );
        assert!(
            ctx.degraded_languages.borrow().is_empty(),
            "a genuine miss is not a degraded scan; got {:?}",
            ctx.degraded_languages.borrow()
        );
    }

    #[test]
    fn resolver_resolved_when_lsp_returns_matching_symbol() {
        use crate::lsp::mock::{MockLspClient, MockLspProvider};
        use crate::lsp::{SymbolInfo, SymbolKind};
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("foo.rs"), "pub fn bar() {}\n").unwrap();
        let client = MockLspClient::new().with_symbols(
            tmp.path().join("foo.rs"),
            vec![SymbolInfo {
                name: "bar".to_string(),
                name_path: "bar".to_string(),
                kind: SymbolKind::Function,
                file: tmp.path().join("foo.rs"),
                start_line: 0,
                end_line: 0,
                range_start_line: None,
                start_col: 0,
                children: vec![],
                detail: None,
            }],
        );
        let lsp = MockLspProvider::with_client(client);
        let c = cand("foo.rs:bar", "docs/spec.md", RefKind::FileSymbol);
        let r = resolve_ref(
            &c,
            &ResolveCtx {
                live_artifact_ids: None,
                legacy_id_lint: false,
                repo_root: tmp.path(),
                memory_globs: &[],
                lsp: Some(lsp),
                degraded_languages: Default::default(),
                basename_index: std::collections::HashMap::new(),
                basename_index_truncated: false,
                gitignore: None,
            },
        );
        assert_eq!(r.verdict, Verdict::Resolved);
    }

    /// Inside a `DocSymbolMemoScope` a file's symbols are asked of the server once however many
    /// references cite it; outside one every reference asks, as before; and a scope that has
    /// ended leaves nothing behind.
    #[test]
    fn a_files_symbols_are_asked_once_inside_a_memo_scope_however_many_refs_cite_it() {
        use crate::lsp::mock::{MockLspClient, MockLspProvider};
        use crate::lsp::{SymbolInfo, SymbolKind};
        use std::sync::atomic::Ordering::SeqCst;
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("foo.rs");
        std::fs::write(&file, "pub fn bar() {}\npub fn baz() {}\n").unwrap();
        let sym = |n: &str| SymbolInfo {
            name: n.to_string(),
            name_path: n.to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 0,
            end_line: 0,
            range_start_line: None,
            start_col: 0,
            children: vec![],
            detail: None,
        };
        let client = std::sync::Arc::new(
            MockLspClient::new().with_symbols(file.clone(), vec![sym("bar"), sym("baz")]),
        );
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: Some(MockLspProvider::with_shared_client(client.clone())),
            degraded_languages: Default::default(),
            basename_index: std::collections::HashMap::new(),
            basename_index_truncated: false,
            gitignore: None,
        };
        let resolve =
            |raw: &str| resolve_ref(&cand(raw, "docs/spec.md", RefKind::FileSymbol), &ctx).verdict;
        let calls = || client.document_symbols_calls.load(SeqCst);

        assert_eq!(resolve("foo.rs:bar"), Verdict::Resolved);
        assert_eq!(resolve("foo.rs:baz"), Verdict::Resolved);
        assert_eq!(calls(), 2, "no scope: every reference asks the server");

        {
            let _scope = DocSymbolMemoScope::begin();
            for raw in ["foo.rs:bar", "foo.rs:baz", "foo.rs:bar"] {
                assert_eq!(resolve(raw), Verdict::Resolved);
            }
            assert_eq!(
                calls(),
                3,
                "three references into one file are ONE more call"
            );
        }

        assert_eq!(resolve("foo.rs:bar"), Verdict::Resolved);
        assert_eq!(calls(), 4, "after the scope ends nothing is remembered");
    }

    /// An impl method is a CHILD of its `impl` block in the document-symbol
    /// tree, so the old flat `syms.iter()` never saw it. Every
    /// `src/foo.rs::method` reference in the docs was reported
    /// `symbol_missing` against a symbol that plainly exists —
    /// `src/server.rs::from_parts` supplied 5 of 50 high findings on
    /// 2026-08-06. Both the bare name and the slash-joined `name_path` must
    /// resolve, since `is_symbol_suffix` admits `/` and docs use both shapes.
    #[test]
    fn resolver_resolves_a_symbol_nested_under_its_impl_block() {
        use crate::lsp::mock::{MockLspClient, MockLspProvider};
        use crate::lsp::{SymbolInfo, SymbolKind};
        let tmp = TempDir::new().unwrap();
        std::fs::write(
            tmp.path().join("foo.rs"),
            "impl Thing { pub fn nested() {} }\n",
        )
        .unwrap();
        let leaf = SymbolInfo {
            name: "nested".to_string(),
            name_path: "Thing/nested".to_string(),
            kind: SymbolKind::Method,
            file: tmp.path().join("foo.rs"),
            start_line: 0,
            end_line: 0,
            range_start_line: None,
            start_col: 0,
            children: vec![],
            detail: None,
        };
        let parent = SymbolInfo {
            name: "Thing".to_string(),
            name_path: "Thing".to_string(),
            kind: SymbolKind::Struct,
            file: tmp.path().join("foo.rs"),
            start_line: 0,
            end_line: 0,
            range_start_line: None,
            start_col: 0,
            children: vec![leaf],
            detail: None,
        };
        let ctx_for = |lsp| ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: Some(lsp),
            degraded_languages: Default::default(),
            basename_index: std::collections::HashMap::new(),
            basename_index_truncated: false,
            gitignore: None,
        };
        let mk_lsp = || {
            MockLspProvider::with_client(
                MockLspClient::new().with_symbols(tmp.path().join("foo.rs"), vec![parent.clone()]),
            )
        };

        // Bare method name, the shape the docs actually use.
        let r = resolve_ref(
            &cand("foo.rs::nested", "docs/spec.md", RefKind::FileSymbol),
            &ctx_for(mk_lsp()),
        );
        assert_eq!(
            r.verdict,
            Verdict::Resolved,
            "bare nested name must resolve"
        );

        // Slash-joined name_path.
        let r = resolve_ref(
            &cand("foo.rs::Thing/nested", "docs/spec.md", RefKind::FileSymbol),
            &ctx_for(mk_lsp()),
        );
        assert_eq!(r.verdict, Verdict::Resolved, "name_path must resolve too");

        // The guard against over-matching: a name absent from the whole tree
        // must still report missing, or this fix would resolve everything.
        let r = resolve_ref(
            &cand("foo.rs::absent", "docs/spec.md", RefKind::FileSymbol),
            &ctx_for(mk_lsp()),
        );
        assert_eq!(r.verdict, Verdict::SymbolMissing);
    }

    // ── Task 8b: path-outside-project + anchor link resolution ───────────────

    #[test]
    fn resolver_unknown_for_path_outside_project() {
        let tmp = TempDir::new().unwrap();
        let r = resolve_ref(
            &cand(
                "../other-repo/src/foo.py",
                "docs/spec.md",
                RefKind::FilePath,
            ),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::Unknown);
        assert!(r
            .notes
            .as_deref()
            .unwrap_or("")
            .contains("outside active project"));
    }

    #[test]
    fn resolver_anchor_resolved_when_heading_present() {
        let tmp = TempDir::new().unwrap();
        let docs = tmp.path().join("docs");
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::write(docs.join("spec.md"), "# Top\n\n## Auth\n\nbody\n").unwrap();
        let r = resolve_ref(
            &cand("#auth", "docs/spec.md", RefKind::Link),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::Resolved);
    }

    #[test]
    fn resolver_anchor_missing_when_heading_absent() {
        let tmp = TempDir::new().unwrap();
        let docs = tmp.path().join("docs");
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::write(docs.join("spec.md"), "# Top\n\n## Auth\n\nbody\n").unwrap();
        let r = resolve_ref(
            &cand("#missing-section", "docs/spec.md", RefKind::Link),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::AnchorMissing);
        assert_eq!(r.severity, Severity::Med);
    }

    /// Basename fallback: bare basename (no `/`) that exists as exactly one
    /// file in the workspace resolves with `ResolvedBasename` + severity Low.
    /// Closes the false-positive class called out in
    /// `docs/issues/archive/2026-05-17-audit-doc-refs-basename-false-positives.md`.
    #[test]
    fn resolver_resolves_by_basename_when_unique() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("src/mrv/readers")).unwrap();
        std::fs::write(
            tmp.path().join("src/mrv/readers/docling_reader.py"),
            "# stub\n",
        )
        .unwrap();

        let mut index = std::collections::HashMap::new();
        index.insert(
            "docling_reader.py".to_string(),
            vec![std::path::PathBuf::from(
                "src/mrv/readers/docling_reader.py",
            )],
        );
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: false,
            gitignore: None,
        };
        let r = resolve_ref(
            &cand(
                "docling_reader.py",
                "docs/decisions/0006.md",
                RefKind::FilePath,
            ),
            &ctx,
        );
        assert_eq!(r.verdict, Verdict::ResolvedBasename);
        assert_eq!(r.severity, Severity::Low);
        assert_eq!(r.severity_reason.as_str(), "basename_match");
        assert!(
            r.notes
                .as_ref()
                .is_some_and(|n| n.contains("src/mrv/readers/docling_reader.py")),
            "notes should cite the resolved path: {:?}",
            r.notes
        );
    }
    /// `file_line` gets the same basename shorthand as `file_path`, and then
    /// range-checks the file it resolved to. Real case: an ADR citing
    /// `process.rs:66-135` for codescout's own spawn path was reported
    /// missing at severity high while `src/lsp/mux/process.rs` sat on disk.
    #[test]
    fn resolver_file_line_resolves_via_unique_basename() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("src/lsp/mux")).unwrap();
        std::fs::write(tmp.path().join("src/lsp/mux/process.rs"), "x\n".repeat(200)).unwrap();

        let mut index = std::collections::HashMap::new();
        index.insert(
            "process.rs".to_string(),
            vec![std::path::PathBuf::from("src/lsp/mux/process.rs")],
        );
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: false,
            gitignore: None,
        };

        let r = resolve_ref(
            &cand(
                "process.rs:66-135",
                "docs/decisions/mux.md",
                RefKind::FileLine,
            ),
            &ctx,
        );
        assert_eq!(r.verdict, Verdict::Resolved, "notes: {:?}", r.notes);
        assert_eq!(r.severity, Severity::Low);
    }

    /// The range is still checked against the *resolved* file, so a basename
    /// hit does not blanket-approve any line number.
    #[test]
    fn resolver_file_line_range_checked_against_resolved_basename() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("src")).unwrap();
        std::fs::write(tmp.path().join("src/tiny.rs"), "a\nb\nc\n").unwrap();

        let mut index = std::collections::HashMap::new();
        index.insert(
            "tiny.rs".to_string(),
            vec![std::path::PathBuf::from("src/tiny.rs")],
        );
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: false,
            gitignore: None,
        };

        let r = resolve_ref(
            &cand("tiny.rs:900", "docs/spec.md", RefKind::FileLine),
            &ctx,
        );
        assert_eq!(r.verdict, Verdict::LineOob);
    }

    /// An ambiguous basename in a `file_line` ref reports as ambiguous
    /// (med) rather than missing (high) — same verdict `file_path` gives.
    #[test]
    fn resolver_file_line_reports_ambiguous_basename() {
        let tmp = TempDir::new().unwrap();
        let mut index = std::collections::HashMap::new();
        index.insert(
            "mod.rs".to_string(),
            vec![
                std::path::PathBuf::from("src/a/mod.rs"),
                std::path::PathBuf::from("src/b/mod.rs"),
            ],
        );
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: false,
            gitignore: None,
        };

        let r = resolve_ref(&cand("mod.rs:12", "docs/spec.md", RefKind::FileLine), &ctx);
        assert_eq!(r.verdict, Verdict::AmbiguousBasename);
        assert_eq!(r.severity, Severity::Med);
    }

    /// An ambiguous basename in a `file_symbol` ref must report as ambiguous, not as a
    /// missing FILE — the file is not missing, it exists twice. `file_path` and
    /// `file_line` already say `AmbiguousBasename` for the identical path part; this is
    /// the third kind catching up.
    ///
    /// Reaches its verdict before the LSP branch, so `lsp: None` is not a limitation
    /// here: an ambiguous path part means there is no single file to ask about.
    ///
    /// docs/issues/archive/2026-08-17-audit-doc-refs-claims-file-missing-for-an-ambiguous-basename.md
    #[test]
    fn resolver_file_symbol_reports_ambiguous_basename() {
        let tmp = TempDir::new().unwrap();
        let mut index = std::collections::HashMap::new();
        index.insert(
            "mod.rs".to_string(),
            vec![
                std::path::PathBuf::from("src/a/mod.rs"),
                std::path::PathBuf::from("src/b/mod.rs"),
            ],
        );
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: false,
            gitignore: None,
        };

        let r = resolve_ref(
            &cand("mod.rs::helper", "docs/spec.md", RefKind::FileSymbol),
            &ctx,
        );
        assert_eq!(r.verdict, Verdict::AmbiguousBasename);
        assert_eq!(r.severity, Severity::Med);
    }

    /// The discriminating half of the pair above. A basename with NO match must still
    /// report `FileMissing` — the fix must not turn every unresolvable path part into
    /// "ambiguous", which would hide genuinely dead references.
    #[test]
    fn resolver_file_symbol_still_reports_file_missing_when_no_file_matches() {
        let tmp = TempDir::new().unwrap();
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: std::collections::HashMap::new(),
            basename_index_truncated: false,
            gitignore: None,
        };

        let r = resolve_ref(
            &cand("gone.rs::helper", "docs/spec.md", RefKind::FileSymbol),
            &ctx,
        );
        assert_eq!(r.verdict, Verdict::FileMissing);
    }

    /// The three ref kinds that accept a basename shorthand, and the one path-part
    /// shape each is given. Held in one place so a new basename-accepting kind has an
    /// obvious home in the parity tests below.
    const BASENAME_KINDS: [(RefKind, &str); 3] = [
        (RefKind::FilePath, "mod.rs"),
        (RefKind::FileLine, "mod.rs:12"),
        (RefKind::FileSymbol, "mod.rs::helper"),
    ];

    fn parity_ctx<'a>(
        repo_root: &'a std::path::Path,
        index: std::collections::HashMap<String, Vec<std::path::PathBuf>>,
    ) -> ResolveCtx<'a> {
        ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root,
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: false,
            gitignore: None,
        }
    }

    /// PARITY. Every bug in this family has been one resolver lagging its siblings on
    /// an identical path part: 2026-05-17 gave `resolve_file_path` and `resolve_link`
    /// the basename index; 2026-08-06 gave `resolve_file_line` the fallback it lacked;
    /// 2026-08-17 fixed a leading-`./` case in the first and then this all-or-nothing
    /// lookup in `resolve_file_symbol`. Four fixes, one shape, each found by a human
    /// reading a wrong report.
    ///
    /// So the invariant is asserted once for ALL kinds rather than per kind. A fifth
    /// resolver that forgets is a red test, not a bug report.
    ///
    /// Scope note: parity binds the **path-part stage only**. What happens after it
    /// legitimately differs — `file_line` range-checks, `file_symbol` asks the LSP —
    /// so the three tests below assert what that stage concluded, never the final
    /// verdict of a successful lookup.
    #[test]
    fn every_basename_kind_reports_ambiguous_for_a_colliding_basename() {
        let tmp = TempDir::new().unwrap();
        for (kind, raw) in BASENAME_KINDS {
            let mut index = std::collections::HashMap::new();
            index.insert(
                "mod.rs".to_string(),
                vec![
                    std::path::PathBuf::from("src/a/mod.rs"),
                    std::path::PathBuf::from("src/b/mod.rs"),
                ],
            );
            let ctx = parity_ctx(tmp.path(), index);

            let r = resolve_ref(&cand(raw, "docs/spec.md", kind), &ctx);
            assert_eq!(
                r.verdict,
                Verdict::AmbiguousBasename,
                "{kind:?} must report ambiguity, not absence, for `{raw}`"
            );
            assert_eq!(r.severity, Severity::Med, "{kind:?}");
        }
    }

    /// The discriminating half: a basename with NO match must still read as missing for
    /// every kind. Without this, a resolver could satisfy the ambiguity test by calling
    /// everything ambiguous and would hide genuinely dead references.
    ///
    /// The variant differs by kind on purpose — `file_symbol` says `FileMissing` because
    /// it can distinguish a missing file from a missing symbol, which the other two
    /// cannot — so the assertion is over the missing FAMILY, not one variant.
    #[test]
    fn every_basename_kind_reports_missing_for_a_basename_with_no_match() {
        let tmp = TempDir::new().unwrap();
        for (kind, raw) in BASENAME_KINDS {
            let ctx = parity_ctx(tmp.path(), std::collections::HashMap::new());

            let r = resolve_ref(&cand(raw, "docs/spec.md", kind), &ctx);
            assert!(
                matches!(r.verdict, Verdict::Missing | Verdict::FileMissing),
                "{kind:?} must report the missing family for `{raw}`, got {:?}",
                r.verdict
            );
        }
    }

    /// A unique basename must get PAST the path-part stage for every kind. The stage's
    /// success is the shared invariant; what each kind does next is its own business, so
    /// this asserts only that neither failure verdict was reached.
    #[test]
    fn every_basename_kind_gets_past_the_path_stage_for_a_unique_basename() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("src/only")).unwrap();
        // 40 lines, so the `file_line` row's `:12` is in range and the stage's success
        // is not masked by a LineOob from a too-short fixture.
        std::fs::write(
            tmp.path().join("src/only/mod.rs"),
            "fn helper() {}\n".repeat(40),
        )
        .unwrap();

        for (kind, raw) in BASENAME_KINDS {
            let mut index = std::collections::HashMap::new();
            index.insert(
                "mod.rs".to_string(),
                vec![std::path::PathBuf::from("src/only/mod.rs")],
            );
            let ctx = parity_ctx(tmp.path(), index);

            let r = resolve_ref(&cand(raw, "docs/spec.md", kind), &ctx);
            assert!(
                !matches!(
                    r.verdict,
                    Verdict::Missing | Verdict::FileMissing | Verdict::AmbiguousBasename
                ),
                "{kind:?} must resolve the unique basename `{raw}`, got {:?}",
                r.verdict
            );
        }
    }

    #[test]
    fn resolver_ambiguous_when_basename_matches_multiple_files() {
        let tmp = TempDir::new().unwrap();
        let mut index = std::collections::HashMap::new();
        index.insert(
            "__init__.py".to_string(),
            vec![
                std::path::PathBuf::from("src/foo/__init__.py"),
                std::path::PathBuf::from("src/bar/__init__.py"),
                std::path::PathBuf::from("src/baz/__init__.py"),
            ],
        );
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: false,
            gitignore: None,
        };
        let r = resolve_ref(
            &cand("__init__.py", "docs/spec.md", RefKind::FilePath),
            &ctx,
        );
        assert_eq!(r.verdict, Verdict::AmbiguousBasename);
        assert_eq!(r.severity, Severity::Med);
        assert_eq!(r.severity_reason.as_str(), "basename_ambiguous");
        assert!(
            r.notes.as_ref().is_some_and(|n| n.contains("3 files")),
            "notes should report match count: {:?}",
            r.notes
        );
    }

    /// A `./`-prefixed ref must reach the basename fallback.
    ///
    /// Reproduces the reported case exactly: a doc quoting Rust —
    /// `include_str!("./render_template.j2")` — where the `./` is resolved by rustc
    /// against the containing `.rs` file, not against anything the doc controls. The
    /// tokenizer splits on `(` and `"`, so by classification time the macro context
    /// is gone and only `./render_template.j2` survives.
    ///
    /// It then landed in a dead zone: `resolve_file_path` joins against `repo_root`,
    /// where a leading `./` buys nothing, and the `/` inside that `./` disqualified
    /// the ref from `try_basename_fallback` — the fallback that exists for precisely
    /// this "named without its full path" case. Unresolvable positionally AND
    /// ineligible for the fallback, so it gated as `missing` / `high` and failed CI
    /// on a correct doc.
    ///
    /// Two `render_template.j2` exist in this repo, so the honest verdict is
    /// `AmbiguousBasename` at Med — informative, and below `--fail-on high`.
    /// docs/issues/archive/2026-08-17-audit-doc-refs-misreads-include-str-arg-as-doc-relative.md
    #[test]
    fn resolver_dot_slash_ref_reaches_the_basename_fallback() {
        let tmp = TempDir::new().unwrap();
        let mut index = std::collections::HashMap::new();
        index.insert(
            "render_template.j2".to_string(),
            vec![
                std::path::PathBuf::from("src/librarian/tools/audit_doc_refs/render_template.j2"),
                std::path::PathBuf::from("src/librarian/tools/legibility_scan/render_template.j2"),
            ],
        );
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: false,
            gitignore: None,
        };
        let r = resolve_ref(
            &cand(
                "./render_template.j2",
                "docs/architecture/augmented-artifacts.md",
                RefKind::FilePath,
            ),
            &ctx,
        );
        assert_eq!(
            r.verdict,
            Verdict::AmbiguousBasename,
            "a `./`-prefixed ref must reach the basename fallback, not gate as missing"
        );
        assert_eq!(r.severity, Severity::Med, "must sit below --fail-on high");
    }

    /// The unique case, so the fix is not merely "stop gating": a `./`-prefixed ref
    /// whose basename is unique still resolves to a concrete file, which is what
    /// keeps a genuinely missing include target catchable.
    #[test]
    fn resolver_dot_slash_ref_resolves_when_the_basename_is_unique() {
        let tmp = TempDir::new().unwrap();
        let mut index = std::collections::HashMap::new();
        index.insert(
            "only_one.j2".to_string(),
            vec![std::path::PathBuf::from("src/somewhere/only_one.j2")],
        );
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: false,
            gitignore: None,
        };
        let r = resolve_ref(&cand("./only_one.j2", "docs/x.md", RefKind::FilePath), &ctx);
        assert_eq!(r.verdict, Verdict::ResolvedBasename);
        assert!(
            r.notes
                .as_ref()
                .is_some_and(|n| n.contains("src/somewhere/only_one.j2")),
            "notes should cite the file it resolved to: {:?}",
            r.notes
        );
    }

    /// The boundary: stripping `./` must not turn a ref with real path structure
    /// into a basename lookup. `./a/b.j2` names a location, so it resolves
    /// positionally or not at all — otherwise the fix would silence genuinely
    /// broken relative paths by matching on their last segment.
    #[test]
    fn resolver_dot_slash_ref_with_real_structure_is_not_basename_resolved() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("src")).unwrap();
        let mut index = std::collections::HashMap::new();
        index.insert(
            "b.j2".to_string(),
            vec![std::path::PathBuf::from("src/elsewhere/b.j2")],
        );
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: false,
            gitignore: None,
        };
        let r = resolve_ref(
            &cand("./src/missing/b.j2", "docs/x.md", RefKind::FilePath),
            &ctx,
        );
        assert_ne!(
            r.verdict,
            Verdict::ResolvedBasename,
            "a multi-segment ref must not be resolved by its last segment"
        );
    }

    /// The other boundary, and the one my own fix threatened: a `./` **link** must
    /// keep gating when it is broken.
    ///
    /// `resolve_link` anchors `./` and `../` to the markdown file's own directory —
    /// unlike `resolve_file_path`, which joins `repo_root`. So in a link the `./` is
    /// real positional intent, and the file-path fix must not leak into it: stripping
    /// `./` there would let a same-named file anywhere in the tree satisfy a link that
    /// points somewhere specific and wrong.
    ///
    /// Before `basename_candidate` existed this held for free — the ref fell out of the
    /// fallback on the slash inside its own `./`. It now needs saying out loud, which is
    /// what this test is for.
    #[test]
    fn resolver_broken_dot_slash_link_still_gates_despite_a_basename_match() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("docs/manual")).unwrap();
        std::fs::create_dir_all(tmp.path().join("docs/elsewhere")).unwrap();
        // The basename exists — but NOT where the link says it is.
        std::fs::write(tmp.path().join("docs/elsewhere/target.md"), "# t\n").unwrap();

        let mut index = std::collections::HashMap::new();
        index.insert(
            "target.md".to_string(),
            vec![std::path::PathBuf::from("docs/elsewhere/target.md")],
        );
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: false,
            gitignore: None,
        };
        let r = resolve_ref(
            &cand("./target.md", "docs/manual/page.md", RefKind::Link),
            &ctx,
        );
        assert_eq!(
            r.verdict,
            Verdict::Missing,
            "a `./` link names a location; a basename match elsewhere must not satisfy it"
        );
    }

    /// And the converse, so the guard above is not simply switching the fallback off
    /// for links: an UNPREFIXED link is genuinely ambiguous in this repo (mdBook pages
    /// are page-relative, the rest of `docs/` is repo-root-relative), so it keeps the
    /// basename fallback it had before.
    #[test]
    fn resolver_unprefixed_link_still_uses_the_basename_fallback() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("docs/elsewhere")).unwrap();
        std::fs::write(tmp.path().join("docs/elsewhere/target.md"), "# t\n").unwrap();

        let mut index = std::collections::HashMap::new();
        index.insert(
            "target.md".to_string(),
            vec![std::path::PathBuf::from("docs/elsewhere/target.md")],
        );
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: false,
            gitignore: None,
        };
        let r = resolve_ref(
            &cand("target.md", "docs/manual/page.md", RefKind::Link),
            &ctx,
        );
        assert_eq!(r.verdict, Verdict::ResolvedBasename);
    }

    /// Still reported, but capped below the CI gate. A bare name earns
    /// `FilePath` from nothing but its extension, so "not found anywhere"
    /// does not prove drift — it may name a file in another repository
    /// (`RELEASES.md` in an ADR about upstream kotlin-lsp).
    #[test]
    fn resolver_still_missing_when_basename_not_in_index() {
        let tmp = TempDir::new().unwrap();
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: std::collections::HashMap::new(),
            basename_index_truncated: false,
            gitignore: None,
        };
        let r = resolve_ref(
            &cand("nonexistent.py", "docs/spec.md", RefKind::FilePath),
            &ctx,
        );
        assert_eq!(r.verdict, Verdict::Missing);
        assert_eq!(r.severity, Severity::Low, "inferred path must not gate CI");
        assert_eq!(r.severity_reason.as_str(), "inferred_path");
    }

    /// The other half of the contract: a ref rooted in a directory that
    /// really exists is unambiguously local, so a miss stays in the gating
    /// band. Without this the cap could silently disarm the whole audit.
    #[test]
    fn resolver_structural_missing_ref_stays_high() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("docs/decisions")).unwrap();
        let r = resolve_ref(
            &cand("docs/decisions/gone.md", "docs/spec.md", RefKind::FilePath),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::Missing);
        assert_eq!(r.severity, Severity::High);
    }

    /// A ref whose root segment does not exist in the repo is relative to
    /// something else, not to the repo root. Real case: an ADR documenting
    /// `dirs::data_local_dir().join("librarian/catalog.db")` — the audit read
    /// `librarian/catalog.db` as repo-relative and gated CI on it, while the
    /// repo's own librarian lives at `src/librarian/`.
    #[test]
    fn resolver_ref_with_absent_root_segment_is_capped() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("src/librarian")).unwrap();
        let r = resolve_ref(
            &cand(
                "librarian/catalog.db",
                "docs/decisions/x.md",
                RefKind::FilePath,
            ),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::Missing);
        assert_eq!(r.severity, Severity::Low);
        assert_eq!(r.severity_reason.as_str(), "inferred_path");
    }

    /// The bug as reported: an MCP method name (`tools/list`) is all-lowercase and
    /// slash-joined, so `is_path_segment` admits it as a path candidate. It resolves
    /// to nothing (no `tools/` at the repo root) and used to cap only to `Med` via
    /// `docs/trackers/**`'s historical-drop — still inflating `n_refs_broken` for a
    /// token that was never a path. The reported reason stays `historical_drop`
    /// (the more specific, location-based explanation); the inferred-evidence floor
    /// only changes the severity, not which reason is surfaced.
    /// docs/issues/archive/2026-08-20-audit-doc-refs-reads-mcp-method-names-as-file-paths.md
    #[test]
    fn mcp_method_name_ref_caps_to_low() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("src")).unwrap();
        let r = resolve_ref(
            &cand("tools/list", "docs/trackers/x.md", RefKind::FilePath),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::Missing);
        assert_eq!(r.severity, Severity::Low);
        assert_eq!(r.severity_reason.as_str(), "historical_drop");
    }

    #[test]
    fn resolver_skips_basename_fallback_when_ref_contains_slash() {
        // Path-prefixed ref (`src/foo/bar.py`) that doesn't exist on disk
        // must remain Missing — even if `bar.py` is in the basename index,
        // we don't second-guess an explicit path.
        let tmp = TempDir::new().unwrap();
        // A real `src/` so the ref is repo-rooted and stays in the gating
        // band; see `resolver_ref_with_absent_root_segment_is_capped`.
        std::fs::create_dir_all(tmp.path().join("src")).unwrap();
        let mut index = std::collections::HashMap::new();
        index.insert(
            "bar.py".to_string(),
            vec![std::path::PathBuf::from("other/place/bar.py")],
        );
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: false,
            gitignore: None,
        };
        let r = resolve_ref(
            &cand("src/foo/bar.py", "docs/spec.md", RefKind::FilePath),
            &ctx,
        );
        assert_eq!(r.verdict, Verdict::Missing);
        assert_eq!(r.severity, Severity::High);
    }
    /// A bare basename absent from an index built from a TRUNCATED walk is "not
    /// reached", not "does not exist". It must not claim `Missing` — the file may
    /// sit in the un-indexed tail. Covers every ref kind that consults the index.
    #[test]
    fn resolver_basename_miss_on_truncated_index_is_unknown_not_missing() {
        let tmp = TempDir::new().unwrap();
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: std::collections::HashMap::new(),
            basename_index_truncated: true,
            gitignore: None,
        };
        for (raw, kind) in [
            ("tail_file.py", RefKind::FilePath),
            ("tail_file.py", RefKind::Link),
            ("tail_file.py:3", RefKind::FileLine),
            ("tail_file.py::run", RefKind::FileSymbol),
        ] {
            let r = resolve_ref(&cand(raw, "docs/spec.md", kind), &ctx);
            assert_eq!(r.verdict, Verdict::Unknown, "{kind:?}");
            // A path/line/symbol ref was already `low` (inferred path); a LINK target was
            // `high`, and keeps `med` so a `--fail-on med` gate still sees it.
            let want = if kind == RefKind::Link {
                Severity::Med
            } else {
                Severity::Low
            };
            assert_eq!(r.severity, want, "{kind:?}");
            assert_eq!(r.severity_reason.as_str(), "basename_index_truncated");
            let notes = r.notes.expect("truncation must be named in the notes");
            assert!(
                notes.contains("truncated"),
                "notes must name the scope: {notes}"
            );
        }
    }
    /// The truncated-index link verdict is never stronger than the `Missing` it replaces:
    /// a link in a memory file was already dropped two bands (`high` -> `low`), and the
    /// truncation cap must not lift it back to `med`.
    #[test]
    fn resolver_truncated_link_severity_never_exceeds_the_missing_it_replaces() {
        let tmp = TempDir::new().unwrap();
        let memory_globs: Vec<globset::Glob> = severity::DEFAULT_MEMORY_GLOBS
            .iter()
            .map(|g| globset::Glob::new(g).unwrap())
            .collect();
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &memory_globs,
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: std::collections::HashMap::new(),
            basename_index_truncated: true,
            gitignore: None,
        };
        let r = resolve_ref(
            &cand("tail_file.md", ".buddy/memory/m.md", RefKind::Link),
            &ctx,
        );
        assert_eq!(r.verdict, Verdict::Unknown);
        assert_eq!(r.severity, Severity::Low, "memory drop must survive");
    }
    /// A truncated index is a prefix of the tree, so a SINGLE indexed copy of a basename is
    /// not proof the file is unique: a twin may sit in the un-indexed tail. Range-checking
    /// the one copy we can see and reporting `line_oob` would be a false claim about a file
    /// the doc may cite correctly. A negative on the copy is therefore `Unknown`; a positive
    /// stays `Resolved`; a complete index is unchanged.
    #[test]
    fn resolver_line_miss_in_single_indexed_copy_of_truncated_index_is_unknown() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("a")).unwrap();
        std::fs::write(tmp.path().join("a/x.py"), "1\n2\n3\n").unwrap();
        let mut index = std::collections::HashMap::new();
        index.insert("x.py".to_string(), vec![std::path::PathBuf::from("a/x.py")]);
        let mk = |truncated: bool, index| ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: truncated,
            gitignore: None,
        };

        let truncated = mk(true, index.clone());
        let r = resolve_ref(
            &cand("x.py:50", "docs/spec.md", RefKind::FileLine),
            &truncated,
        );
        assert_eq!(r.verdict, Verdict::Unknown, "{r:?}");
        assert_eq!(r.severity, Severity::Low);
        assert_eq!(r.severity_reason, SeverityReason::BasenameIndexTruncated);
        let notes = r.notes.expect("the scope must be named");
        assert!(
            notes.contains("a/x.py") && notes.contains("truncated"),
            "notes must name the copy examined and the truncation: {notes}"
        );
        // A positive on the copy we can see is still a positive.
        let r = resolve_ref(
            &cand("x.py:2", "docs/spec.md", RefKind::FileLine),
            &truncated,
        );
        assert_eq!(r.verdict, Verdict::Resolved);

        // Silence on a trustworthy negative: a complete index keeps `line_oob`.
        let complete = mk(false, index);
        let r = resolve_ref(
            &cand("x.py:50", "docs/spec.md", RefKind::FileLine),
            &complete,
        );
        assert_eq!(r.verdict, Verdict::LineOob);
        assert_eq!(r.severity, Severity::Med);
    }

    /// The `file_symbol` twin of the line test: the symbol is absent from the one indexed
    /// copy, but the doc may cite the twin in the un-indexed tail.
    #[test]
    fn resolver_symbol_miss_in_single_indexed_copy_of_truncated_index_is_unknown() {
        use crate::lsp::mock::{MockLspClient, MockLspProvider};
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("a")).unwrap();
        std::fs::write(tmp.path().join("a/foo.rs"), "pub fn bar() {}\n").unwrap();
        let mut index = std::collections::HashMap::new();
        index.insert(
            "foo.rs".to_string(),
            vec![std::path::PathBuf::from("a/foo.rs")],
        );
        let run = |truncated: bool| {
            // MockLspClient::new() answers with no symbols for any file.
            let lsp = MockLspProvider::with_client(MockLspClient::new());
            resolve_ref(
                &cand("foo.rs:renamed_baz", "docs/spec.md", RefKind::FileSymbol),
                &ResolveCtx {
                    live_artifact_ids: None,
                    legacy_id_lint: false,
                    repo_root: tmp.path(),
                    memory_globs: &[],
                    lsp: Some(lsp),
                    degraded_languages: Default::default(),
                    basename_index: index.clone(),
                    basename_index_truncated: truncated,
                    gitignore: None,
                },
            )
        };

        let r = run(true);
        assert_eq!(r.verdict, Verdict::Unknown, "{r:?}");
        assert_eq!(r.severity, Severity::Low);
        assert_eq!(r.severity_reason, SeverityReason::BasenameIndexTruncated);
        assert!(r.notes.expect("scope named").contains("truncated"));

        // Silence on a trustworthy negative.
        assert_eq!(run(false).verdict, Verdict::SymbolMissing);
    }

    /// `resolved_basename` on a single indexed copy of a truncated index: the file exists, so
    /// the verdict stays, but the note must not leave the reader believing the match is unique.
    #[test]
    fn resolver_single_copy_basename_hit_on_truncated_index_says_uniqueness_is_unproven() {
        let tmp = TempDir::new().unwrap();
        let mut index = std::collections::HashMap::new();
        index.insert(
            "bar.py".to_string(),
            vec![std::path::PathBuf::from("pkg/bar.py")],
        );
        let mk = |truncated: bool, index| ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: truncated,
            gitignore: None,
        };
        let r = resolve_ref(
            &cand("bar.py", "docs/spec.md", RefKind::FilePath),
            &mk(true, index.clone()),
        );
        assert_eq!(r.verdict, Verdict::ResolvedBasename);
        let notes = r.notes.unwrap();
        assert!(
            notes.contains("pkg/bar.py") && notes.contains("truncated"),
            "{notes}"
        );

        // Complete index: the output is byte-for-byte what it always was.
        let r = resolve_ref(
            &cand("bar.py", "docs/spec.md", RefKind::FilePath),
            &mk(false, index),
        );
        assert_eq!(r.notes.unwrap(), "resolved by basename to pkg/bar.py");
    }

    /// A ref carrying a `/` never reaches the basename index, so truncation changes nothing
    /// for it — including the line and symbol kinds.
    #[test]
    fn resolver_slashed_line_ref_is_unaffected_by_a_truncated_index() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("src")).unwrap();
        let mut index = std::collections::HashMap::new();
        index.insert("x.py".to_string(), vec![std::path::PathBuf::from("a/x.py")]);
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: true,
            gitignore: None,
        };
        let r = resolve_ref(&cand("src/x.py:5", "docs/spec.md", RefKind::FileLine), &ctx);
        assert_eq!(r.verdict, Verdict::Missing);
    }

    /// A path-prefixed ref never consults the basename index, so truncation is not
    /// a reason to doubt its `Missing`.
    #[test]
    fn resolver_slash_ref_stays_missing_on_truncated_index() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("src")).unwrap();
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: std::collections::HashMap::new(),
            basename_index_truncated: true,
            gitignore: None,
        };
        let r = resolve_ref(
            &cand("src/gone/tail_file.py", "docs/spec.md", RefKind::FilePath),
            &ctx,
        );
        assert_eq!(r.verdict, Verdict::Missing);
        assert_eq!(r.severity, Severity::High);
    }

    /// Truncation only weakens a MISS; a hit in the indexed portion is true.
    #[test]
    fn resolver_basename_hit_on_truncated_index_still_resolves() {
        let tmp = TempDir::new().unwrap();
        let mut index = std::collections::HashMap::new();
        index.insert(
            "bar.py".to_string(),
            vec![std::path::PathBuf::from("pkg/bar.py")],
        );
        let ctx = ResolveCtx {
            live_artifact_ids: None,
            legacy_id_lint: false,
            repo_root: tmp.path(),
            memory_globs: &[],
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: index,
            basename_index_truncated: true,
            gitignore: None,
        };
        let r = resolve_ref(&cand("bar.py", "docs/spec.md", RefKind::FilePath), &ctx);
        assert_eq!(r.verdict, Verdict::ResolvedBasename);
    }

    #[test]
    fn resolver_resolved_for_in_bounds_line_range() {
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("foo.rs"), "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n").unwrap();
        let r = resolve_ref(
            &cand("foo.rs:3-7", "docs/spec.md", RefKind::FileLine),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::Resolved);
    }

    #[test]
    fn resolver_line_oob_for_range_past_eof() {
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("foo.rs"), "1\n2\n3\n").unwrap();
        let r = resolve_ref(
            &cand("foo.rs:50-60", "docs/spec.md", RefKind::FileLine),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::LineOob);
    }

    #[test]
    fn resolver_line_oob_for_inverted_range() {
        // start > end should be LineOob, not silently accepted.
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("foo.rs"), "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n").unwrap();
        let r = resolve_ref(
            &cand("foo.rs:7-3", "docs/spec.md", RefKind::FileLine),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::LineOob);
    }

    #[test]
    fn resolver_link_with_dot_dot_resolves_relative_to_md_file_parent() {
        // Markdown convention: `[text](../path)` is relative to the file
        // containing the link, not to the project root. Pre-fix the resolver
        // joined repo_root + raw_ref unconditionally, so `../manual/X.md` from
        // `docs/agents/foo.md` looked for `<repo>/../manual/X.md` (outside the
        // repo) instead of `<repo>/docs/manual/X.md` — the file the doc
        // author actually meant.
        let tmp = TempDir::new().unwrap();
        // The md_file's parent dir must exist so the OS can traverse `..`
        // segments during `Path::exists`. In real audits this is guaranteed
        // (we're auditing a file that exists). Mirror that here.
        let agents_dir = tmp.path().join("docs/agents");
        std::fs::create_dir_all(&agents_dir).unwrap();
        std::fs::write(agents_dir.join("claude-code.md"), "# agents\n").unwrap();
        let target_dir = tmp.path().join("docs/manual/src/concepts");
        std::fs::create_dir_all(&target_dir).unwrap();
        std::fs::write(target_dir.join("superpowers.md"), "# Superpowers\n").unwrap();

        let r = resolve_ref(
            &cand(
                "../manual/src/concepts/superpowers.md",
                "docs/agents/claude-code.md",
                RefKind::Link,
            ),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(
            r.verdict,
            Verdict::Resolved,
            "../-relative link should resolve against md_file's parent; got {:?}",
            r
        );
    }

    #[test]
    fn resolver_link_with_dot_slash_resolves_relative_to_md_file_parent() {
        // Same convention applies to explicit `./` links — relative to the
        // md_file's parent directory.
        let tmp = TempDir::new().unwrap();
        let docs = tmp.path().join("docs/agents");
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::write(docs.join("sibling.md"), "# Sibling\n").unwrap();

        let r = resolve_ref(
            &cand("./sibling.md", "docs/agents/claude-code.md", RefKind::Link),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::Resolved);
    }

    #[test]
    fn resolver_link_without_explicit_relative_prefix_still_repo_root_rooted() {
        // Regression guard: refs that do NOT start with `./` or `../` continue
        // to resolve against repo_root, matching the existing project
        // convention of writing repo-root-relative paths inside docs that
        // live one subdir deep.
        let tmp = TempDir::new().unwrap();
        let src = tmp.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("lib.rs"), "fn main() {}\n").unwrap();

        let r = resolve_ref(
            &cand("src/lib.rs", "docs/agents/claude-code.md", RefKind::Link),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(
            r.verdict,
            Verdict::Resolved,
            "repo-root-relative link should keep resolving against repo_root; got {:?}",
            r
        );
    }
    /// `docs/manual/src/**` is an mdBook, where an internal link with no `./`
    /// prefix is page-relative — writing it repo-root-relative would break the
    /// rendered book. Both conventions live in this repo, so both must resolve; the
    /// sibling test above pins the repo-root half.
    #[test]
    fn resolver_link_resolves_page_relative_inside_the_mdbook() {
        let tmp = TempDir::new().unwrap();
        let cfg = tmp.path().join("docs/manual/src/configuration");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(cfg.join("project-toml.md"), "# Project toml\n").unwrap();

        let r = resolve_ref(
            &cand(
                "configuration/project-toml.md",
                "docs/manual/src/architecture.md",
                RefKind::Link,
            ),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::Resolved);

        // Over-match guard: accepting both conventions must not accept a link that
        // exists under neither.
        let r = resolve_ref(
            &cand(
                "configuration/nope.md",
                "docs/manual/src/architecture.md",
                RefKind::Link,
            ),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::Missing);
    }

    /// A cross-file link may address a heading inside another page. Only the path
    /// part names a file, so stat'ing the whole string reports an existing page as a
    /// missing file — which is strictly worse than saying nothing about the anchor.
    #[test]
    fn resolver_link_strips_the_fragment_before_resolving_the_path() {
        let tmp = TempDir::new().unwrap();
        let concepts = tmp.path().join("docs/manual/src/concepts");
        std::fs::create_dir_all(&concepts).unwrap();
        std::fs::write(
            concepts.join("lite-stack.md"),
            "# Lite stack\n\n## The tradeoff\n",
        )
        .unwrap();

        for raw in [
            "../concepts/lite-stack.md#the-tradeoff",
            "lite-stack.md#the-tradeoff",
        ] {
            let r = resolve_ref(
                &cand(raw, "docs/manual/src/concepts/security.md", RefKind::Link),
                &ctx(tmp.path(), &[]),
            );
            assert_eq!(r.verdict, Verdict::Resolved, "{raw}");
        }

        // Over-match guard: a fragment is not a licence to invent the file.
        let r = resolve_ref(
            &cand(
                "../concepts/gone.md#whatever",
                "docs/manual/src/concepts/security.md",
                RefKind::Link,
            ),
            &ctx(tmp.path(), &[]),
        );
        assert_eq!(r.verdict, Verdict::Missing);
    }

    // ---- RefKind::ArtifactId -------------------------------------------------
    //
    // These resolve against a SET, never the filesystem, so each one supplies its own
    // `live_artifact_ids`. The sibling `ctx()` helper passes `None`, which disables the
    // check — that asymmetry is the point of `artifact_id_none_disables_the_check`
    // below, and it is why adding this verdict did not need any existing test edited.

    const DEAD: &str = "403e3fad0356f171";
    const LIVE: &str = "3df245c295e3833d";

    fn ids(list: &[&str]) -> Option<std::collections::HashSet<String>> {
        Some(list.iter().map(|s| (*s).to_string()).collect())
    }

    fn id_ctx<'a>(
        root: &'a Path,
        globs: &'a [globset::Glob],
        live: Option<std::collections::HashSet<String>>,
    ) -> ResolveCtx<'a> {
        ResolveCtx {
            repo_root: root,
            memory_globs: globs,
            lsp: None,
            degraded_languages: Default::default(),
            basename_index: std::collections::HashMap::new(),
            basename_index_truncated: false,
            gitignore: None,
            live_artifact_ids: live,
            legacy_id_lint: false,
        }
    }

    fn id_cand(raw: &str, md_file: &str, position: RefPosition) -> RefCandidate {
        RefCandidate {
            md_file: md_file.to_string(),
            md_line: 1,
            raw_ref: raw.to_string(),
            ref_kind: RefKind::ArtifactId,
            position,
        }
    }

    #[test]
    fn artifact_id_in_the_catalog_resolves() {
        let tmp = TempDir::new().unwrap();
        let r = resolve_ref(
            &id_cand(LIVE, "docs/trackers/t.md", RefPosition::InlineSpan),
            &id_ctx(tmp.path(), &[], ids(&[LIVE])),
        );
        assert_eq!(r.verdict, Verdict::Resolved);
    }

    #[test]
    fn artifact_id_absent_from_the_catalog_is_artifact_missing() {
        let tmp = TempDir::new().unwrap();
        // NOT `docs/trackers/…` — `trackers` is in `DEFAULT_HISTORICAL_DIRS`, so a
        // tracker takes `historical_drop` and lands a band lower. Discovered by this
        // test failing against a plan that asserted the opposite.
        let r = resolve_ref(
            &id_cand(DEAD, "docs/conventions/x.md", RefPosition::InlineSpan),
            &id_ctx(tmp.path(), &[], ids(&[LIVE])),
        );
        assert_eq!(r.verdict, Verdict::ArtifactMissing);
        // High: the gate bites here as of 2026-09-14. It landed at `med` first and was
        // tightened only once the live corpus measured 0 gating instances against a
        // locally-tightened binary — the reconciliation is the precondition, not a
        // follow-up. The `--fail-on high` run that is supposed to prove it was VACUOUS
        // while this sat at `med`, because no `ArtifactMissing` could reach `high` to
        // be counted; that is why the measurement had to be taken with the arm moved.
        assert_eq!(r.severity, Severity::High);
        assert_eq!(r.severity_reason, SeverityReason::PolicyDefault);
    }

    /// The filesystem must not be consulted, and this is the test that proves it.
    ///
    /// `repo_root` is an empty tempdir, so `docs/trackers/t.md` does not exist. A
    /// resolver that fell back to "does the file exist" would have to report something
    /// about that absence; the id's fate depends only on the set.
    #[test]
    fn artifact_id_resolution_never_touches_the_filesystem() {
        let tmp = TempDir::new().unwrap();
        assert!(!tmp.path().join("docs/trackers/t.md").exists());
        let r = resolve_ref(
            &id_cand(LIVE, "docs/trackers/t.md", RefPosition::InlineSpan),
            &id_ctx(tmp.path(), &[], ids(&[LIVE])),
        );
        assert_eq!(r.verdict, Verdict::Resolved);
    }

    /// A document quoting its OWN id is labelling itself, not citing something gone.
    ///
    /// Load-bearing because trackers routinely carry their artifact id in a header, and
    /// the id of a file is a pure function of its path — so without this carve-out every
    /// such header reports broken the moment the check is switched on.
    #[test]
    fn artifact_id_self_citation_resolves_even_when_absent_from_the_set() {
        let tmp = TempDir::new().unwrap();
        let rel = "docs/trackers/self.md";
        let own = crate::librarian::ids::artifact_id_from_abs(&tmp.path().join(rel));
        let r = resolve_ref(
            &id_cand(&own, rel, RefPosition::InlineSpan),
            &id_ctx(tmp.path(), &[], ids(&[])),
        );
        assert_eq!(r.verdict, Verdict::Resolved);

        // Discriminator: the SAME id cited from a DIFFERENT file is not a self-citation
        // and must still report. Without this, a carve-out that resolved everything
        // would pass the assertion above.
        let elsewhere = resolve_ref(
            &id_cand(&own, "docs/trackers/other.md", RefPosition::InlineSpan),
            &id_ctx(tmp.path(), &[], ids(&[])),
        );
        assert_eq!(elsewhere.verdict, Verdict::ArtifactMissing);
    }

    /// `None` means "this run did not load the catalog", which must not become "every
    /// id is dead". The audit runs in a gated CI job; a catalog read that did not happen
    /// would otherwise red it with hundreds of confident, wrong findings.
    #[test]
    fn artifact_id_none_disables_the_check() {
        let tmp = TempDir::new().unwrap();
        let r = resolve_ref(
            &id_cand(DEAD, "docs/trackers/t.md", RefPosition::InlineSpan),
            &id_ctx(tmp.path(), &[], None),
        );
        assert_eq!(r.verdict, Verdict::Resolved);
    }

    /// The sanctioned escape for writing a dead id deliberately.
    ///
    /// Both halves are asserted together because the pair IS the claim: a fence drops the
    /// band, inline backticks do not. Asserting only the fence would pass equally if the
    /// cap had been written to fire on every position.
    #[test]
    fn a_fenced_dead_id_is_capped_and_an_inline_one_is_not() {
        let tmp = TempDir::new().unwrap();
        let fenced = resolve_ref(
            &id_cand(DEAD, "docs/conventions/x.md", RefPosition::FencedBlock),
            &id_ctx(tmp.path(), &[], ids(&[])),
        );
        let inline = resolve_ref(
            &id_cand(DEAD, "docs/conventions/x.md", RefPosition::InlineSpan),
            &id_ctx(tmp.path(), &[], ids(&[])),
        );
        assert_eq!(fenced.verdict, Verdict::ArtifactMissing);
        assert_eq!(inline.verdict, Verdict::ArtifactMissing);
        // Now that `ArtifactMissing` defaults to `High`, `cap_code_block` is no longer
        // inert and this pair asserts the escape itself rather than only its wiring.
        // The inline half is the discriminator: a cap written to fire on every position
        // would satisfy the fenced assertion alone.
        assert_eq!(fenced.severity, Severity::Med);
        assert_eq!(fenced.severity_reason, SeverityReason::CodeBlock);
        assert_eq!(inline.severity, Severity::High);
    }

    /// The tightening step's regression guard, written now while the reasoning is live.
    ///
    /// Calls `cap_code_block` directly with `High` — the band `ArtifactMissing` will carry
    /// once `default_severity` is moved — so the escape hatch is proven to work BEFORE the
    /// change that makes it load-bearing, rather than discovered broken afterwards.
    /// The plan for this feature asserted the cap applied "for free"; it did not, because
    /// the cap is verdict-guarded and did not name this verdict.
    #[test]
    fn cap_code_block_bites_artifact_missing() {
        let (sev, reason) = severity::cap_code_block(
            Verdict::ArtifactMissing,
            super::super::RefPosition::FencedBlock,
            Severity::High,
            SeverityReason::PolicyDefault,
        );
        assert_eq!(sev, Severity::Med);
        assert_eq!(reason, SeverityReason::CodeBlock);

        // Discriminator: an inline id at the same band is untouched.
        let (sev_inline, _) = severity::cap_code_block(
            Verdict::ArtifactMissing,
            super::super::RefPosition::InlineSpan,
            Severity::High,
            SeverityReason::PolicyDefault,
        );
        assert_eq!(sev_inline, Severity::High);
    }

    /// Location drops are keyed on the citing file, not the verdict, so they SHOULD
    /// already cover a new verdict. Asserted rather than assumed — that is the whole
    /// difference between inheriting behaviour and believing you inherited it. Two of
    /// the four did; the historical one needed an exemption, found by this test failing.
    #[test]
    fn archive_and_issues_drops_apply_to_artifact_missing() {
        let tmp = TempDir::new().unwrap();
        let at = |f: &str| {
            resolve_ref(
                &id_cand(DEAD, f, RefPosition::InlineSpan),
                &id_ctx(tmp.path(), &[], ids(&[])),
            )
        };
        assert_eq!(
            at("docs/issues/archive/2026-01-01-x.md").severity_reason,
            SeverityReason::ArchiveDrop
        );
        assert_eq!(
            at("docs/issues/2026-01-01-x.md").severity_reason,
            SeverityReason::IssuesDrop
        );
        // A tracker keeps the FULL band despite `trackers` being in
        // `DEFAULT_HISTORICAL_DIRS`, because `ArtifactMissing` is exempt from that one
        // drop. Without the exemption this is `HistoricalDrop`, and the 132 instances in
        // `docs/trackers/**` and `docs/superpowers/**` — including every one of the work
        // queue's 22, the defect that motivated the check — could never red the gate.
        assert_eq!(
            at("docs/trackers/t.md").severity_reason,
            SeverityReason::PolicyDefault
        );
        assert_eq!(
            at("docs/conventions/x.md").severity_reason,
            SeverityReason::PolicyDefault
        );
    }

    /// The historical exemption is scoped to `ArtifactMissing` and must not leak.
    ///
    /// This is the test that makes the exemption honest. Asserting only that an id keeps
    /// its band in a tracker would pass equally if `historical_drop` had been deleted
    /// outright — which would silently re-band every path, line and symbol citation in
    /// `docs/plans/`, `docs/superpowers/` and `docs/trackers/` at once. A missing PATH in
    /// the same file must still drop, and for a reason that does not apply to ids: a path
    /// that moved is precisely the history this drop exists to tolerate, whereas a dead
    /// id means the file is still there and its key changed.
    #[test]
    fn the_historical_exemption_does_not_leak_to_other_ref_kinds() {
        let tracker = Path::new("docs/trackers/t.md");
        let (_, id_reason) =
            severity::apply_drops(Verdict::ArtifactMissing, tracker, Severity::High, &[]);
        let (_, path_reason) =
            severity::apply_drops(Verdict::Missing, tracker, Severity::High, &[]);
        assert_eq!(id_reason, SeverityReason::PolicyDefault);
        assert_eq!(path_reason, SeverityReason::HistoricalDrop);

        // And the exemption is historical-only: an id in an ARCHIVED file still drops,
        // because there the citing document really is retired.
        let (_, archived) = severity::apply_drops(
            Verdict::ArtifactMissing,
            Path::new("docs/issues/archive/2026-01-01-x.md"),
            Severity::High,
            &[],
        );
        assert_eq!(archived, SeverityReason::ArchiveDrop);
    }
}
