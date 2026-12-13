// src/librarian/tools/audit_doc_refs/mod.rs
use serde::{Deserialize, Serialize};

pub mod code_comments;
pub mod parser;
pub mod resolver;
pub mod severity;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefKind {
    FilePath,
    FileLine,
    FileSymbol,
    ModulePath,
    Link,
    /// A 16-hex librarian artifact id, as written in prose: `` `eb537287b378caf9` ``.
    ///
    /// Unlike every sibling, this one does not resolve against the filesystem —
    /// `id = sha256(abs_path)`, so the id IS the path, hashed. It is a legacy form to
    /// migrate to `[[key]]` ([`Verdict::LegacyId`]), never a gate (K7).
    ArtifactId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefPosition {
    InlineSpan,
    FencedBlock,
    LinkTarget,
    /// Bare prose — a path written without backticks or link markup.
    ///
    /// Produced only by `parser::parse_prose_refs`, which only the source-comment
    /// path calls. Markdown deliberately does not scan prose: in a document, a
    /// path mentioned in a sentence is as often an example as a citation, and
    /// admitting them would drown the report. In a **code comment** the reverse
    /// holds — `// see docs/issues/foo.md` is a pointer, and the backticks are
    /// a style habit rather than a signal of intent.
    Prose,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefCandidate {
    pub md_file: String,
    pub md_line: u32,
    pub raw_ref: String,
    pub ref_kind: RefKind,
    pub position: RefPosition,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParseWarning {
    pub md_file: String,
    pub line: u32,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// File / symbol resolved by literal path match.
    Resolved,
    /// File resolved via basename fallback (raw_ref had no `/`; exactly one
    /// file in the repo matched the basename). Lower confidence than `Resolved`
    /// — the doc didn't specify the path, we inferred it.
    ResolvedBasename,
    /// File / symbol could not be located at all.
    Missing,
    FileMissing,
    SymbolMissing,
    LineOob,
    AnchorMissing,
    /// Basename fallback matched more than one file. The reference is not
    /// broken per se, but it's ambiguous — the doc should specify the path.
    AmbiguousBasename,
    /// A 16-hex artifact id (E4d-R7, K7). The id is the old identity, `sha256(abs_path)`, and
    /// the derived index addresses a document by its `key`, so the citation is a form to
    /// migrate and not a defect to gate.
    ///
    /// `Low`, in the `Resolved` bucket, so `--fail-on` never counts it. Every 16-hex citation
    /// other than the document's own id takes it.
    /// `notes` holds the remedy, with the `[[key]]` form when the id names a keyed document of
    /// this checkout.
    LegacyId,
    Unknown,
    External,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    High,
    Med,
    Low,
}

/// Why a finding carries the severity it does.
///
/// This was a bare `&'static str` until 2026-08-17, set from thirteen literals scattered
/// across `severity.rs` and `resolver.rs`. `Verdict` and `Severity` beside it were already
/// serde enums — discoverable, greppable, exhaustive — while the one field a reader most
/// needs in order to interpret a report had no enumerable domain at all. The cost was
/// measured on the way in: a filter written against a guessed `"ok"` printed resolved refs
/// as problems, and a `med` cap was attributed to `issues_drop` when `inferred_path` was
/// doing the work. Both are the same defect, which is that the domain could only be
/// learned by reading every producer.
///
/// Serialization is unchanged: `rename_all = "snake_case"` reproduces the exact strings
/// the literals emitted, so no consumer of the JSON sees a difference.
///
/// [`Self::as_str`] and [`Self::explain`] are both exhaustive matches on purpose — adding
/// a variant without describing it is a compile error, which is the property a const array
/// of names cannot give.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeverityReason {
    /// No cap applied — the verdict's own default band.
    PolicyDefault,
    /// Resolved through the basename index: the ref named a file without its path, and
    /// exactly one file in the repo carried that basename.
    BasenameMatch,
    /// The basename matched more than one file, so the ref is ambiguous rather than broken.
    BasenameAmbiguous,
    /// A bare-basename ref found nothing — or, for a `path:line` / `path::symbol` ref, only
    /// a single copy that could not be judged — but the basename index was cut off at its file
    /// cap, so "nothing" means "not reached" and a lone copy is not proof of uniqueness.
    BasenameIndexTruncated,
    /// The LSP answered without the symbol but tree-sitter finds it — the server is
    /// mid-index, so the scan is degraded rather than the reference wrong.
    LspBehindAst,
    /// The ref's claim to be repo-relative was INFERRED, not syntactic: no separator at
    /// all, or a root segment absent from the repo. Keeps `high` for "definitely a local
    /// path, definitely gone".
    InferredPath,
    /// Cited inside a fenced code block, where a path is often illustrative rather than a
    /// reference.
    CodeBlock,
    /// `.gitignore` declares the target generated or machine-local, so its absence from a
    /// clean checkout is expected.
    GitignoredPath,
    /// Found in a source code comment rather than prose.
    CodeCommentCapped,
    /// In a released section of a changelog — history, which must not be rewritten to
    /// satisfy a linter.
    ReleasedHistory,
    /// The citing document lives under an `archive/` directory: a retired document citing
    /// a moved path is expected and must not gate.
    ArchiveDrop,
    /// The citing document is a memory file.
    MemoryDrop,
    /// The citing document is a bug file under `docs/issues/`.
    IssuesDrop,
    /// The citing document lives in a dated-record directory (plans, research, reviews).
    HistoricalDrop,
}

impl SeverityReason {
    /// Every variant. Kept in step with the type by [`Self::as_str`]'s exhaustive match:
    /// a new variant fails to compile there long before anyone notices this array.
    pub const ALL: [SeverityReason; 14] = [
        SeverityReason::PolicyDefault,
        SeverityReason::BasenameMatch,
        SeverityReason::BasenameAmbiguous,
        SeverityReason::BasenameIndexTruncated,
        SeverityReason::LspBehindAst,
        SeverityReason::InferredPath,
        SeverityReason::CodeBlock,
        SeverityReason::GitignoredPath,
        SeverityReason::CodeCommentCapped,
        SeverityReason::ReleasedHistory,
        SeverityReason::ArchiveDrop,
        SeverityReason::MemoryDrop,
        SeverityReason::IssuesDrop,
        SeverityReason::HistoricalDrop,
    ];

    /// The wire value — identical to the string literal this variant replaced.
    pub fn as_str(self) -> &'static str {
        match self {
            SeverityReason::PolicyDefault => "policy_default",
            SeverityReason::BasenameMatch => "basename_match",
            SeverityReason::BasenameAmbiguous => "basename_ambiguous",
            SeverityReason::BasenameIndexTruncated => "basename_index_truncated",
            SeverityReason::LspBehindAst => "lsp_behind_ast",
            SeverityReason::InferredPath => "inferred_path",
            SeverityReason::CodeBlock => "code_block",
            SeverityReason::GitignoredPath => "gitignored_path",
            SeverityReason::CodeCommentCapped => "code_comment_capped",
            SeverityReason::ReleasedHistory => "released_history",
            SeverityReason::ArchiveDrop => "archive_drop",
            SeverityReason::MemoryDrop => "memory_drop",
            SeverityReason::IssuesDrop => "issues_drop",
            SeverityReason::HistoricalDrop => "historical_drop",
        }
    }

    /// One sentence a reader can act on, without opening the producer.
    ///
    /// This is the field's real payload. A reason name tells you which branch fired; it
    /// does not tell you whether the finding is your problem — and the difference between
    /// "your severity was capped because the path was inferred" and "capped because the
    /// citing file is archived" changes what you do next.
    pub fn explain(self) -> &'static str {
        match self {
            SeverityReason::PolicyDefault => "no cap applied — the verdict's default band",
            SeverityReason::BasenameMatch => {
                "resolved through the basename index — the ref omitted its path and exactly \
                 one file matched"
            }
            SeverityReason::BasenameAmbiguous => {
                "the basename matches several files — ambiguous, not broken; name the path"
            }
            SeverityReason::BasenameIndexTruncated => {
                "the basename index stopped at its file cap — the file, or a same-named twin \
                 the doc may mean, can sit in the un-indexed part of the tree; name its path \
                 to verify"
            }
            SeverityReason::LspBehindAst => {
                "the LSP is mid-index and tree-sitter disagrees with it — the scan is \
                 degraded, not the reference"
            }
            SeverityReason::InferredPath => {
                "the ref's claim to be repo-relative was inferred, not syntactic — capped \
                 so `high` still means definitely-local-and-definitely-gone"
            }
            SeverityReason::CodeBlock => {
                "cited inside a fenced code block, where a path is often illustrative"
            }
            SeverityReason::GitignoredPath => {
                "`.gitignore` declares the target generated or machine-local, so its \
                 absence is expected"
            }
            SeverityReason::CodeCommentCapped => "found in a source comment rather than prose",
            SeverityReason::ReleasedHistory => {
                "a released changelog section — history, which must not be rewritten to \
                 satisfy a linter"
            }
            SeverityReason::ArchiveDrop => {
                "the citing document is archived — a retired doc citing a moved path is \
                 expected and must not gate"
            }
            SeverityReason::MemoryDrop => "the citing document is a memory file",
            SeverityReason::IssuesDrop => "the citing document is a bug file under `docs/issues/`",
            SeverityReason::HistoricalDrop => {
                "the citing document is a dated record (plans, research, reviews)"
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    pub verdict: Verdict,
    pub severity: Severity,
    pub severity_reason: SeverityReason,
    pub notes: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Finding {
    pub candidate: RefCandidate,
    pub resolution: Resolution,
}

/// A scan's degradation state: which languages came back incomplete, and why.
///
/// Bundled rather than threaded as two parallel arguments so the language list and the
/// causes behind it cannot drift apart — the whole defect this replaces came from a
/// surface that carried the languages and dropped the reasons.
#[derive(Debug, Clone, Default)]
pub struct Degradation {
    /// Languages whose resolutions were incomplete, sorted and deduplicated.
    pub languages: Vec<String>,
    /// Per-language causes, sorted and deduplicated.
    /// See [`resolver::DegradedCause`] for what each one means and what it implies.
    pub causes: std::collections::BTreeMap<String, Vec<String>>,
    /// Whether the basename index stopped at its file cap. Carried here, beside the other
    /// "this scan saw less than the whole tree" facts, but deliberately NOT part of
    /// [`Degradation::is_degraded`]: that flag reports the LSP, and a truncated index has its
    /// own marker (`scan_meta.basename_index_truncated`) and its own per-finding verdict.
    pub basename_index_truncated: bool,
}

impl Degradation {
    /// Whether the LSP left resolutions incomplete — the `scan_meta.degraded` flag. LSP
    /// only: a truncated basename index is [`Degradation::basename_index_truncated`].
    pub fn is_degraded(&self) -> bool {
        !self.languages.is_empty()
    }
}

use crate::librarian::tools::{LibrarianRecoverableError, ToolContext};
use anyhow::Result;
use serde_json::{json, Value};

#[derive(Debug, Deserialize)]
pub struct AuditArgs {
    #[serde(default)]
    pub paths: Option<Vec<String>>,
    #[serde(default = "default_fail_on")]
    pub fail_on: String,
    #[serde(default)]
    pub scope: Option<String>,
    /// File of accepted findings (see `Baseline`); relative to the project root.
    #[serde(default)]
    pub baseline: Option<String>,
    /// Write the findings that reach `fail_on` to `baseline`, then exit 0.
    #[serde(default)]
    pub write_baseline: bool,
}

fn default_fail_on() -> String {
    "never".to_string()
}

/// The default scan set.
///
/// `CHANGELOG.md` and `CONTRIBUTING.md` are enumerated explicitly because the rest
/// of this list covers `docs/**` plus two conventional filenames — a root-level
/// project doc that is neither `CLAUDE.md` nor `README.md` was never in scope, and
/// there was no exclusion to notice, only an absence. Both went unscanned for the
/// project's whole life; the first default run over them found a real broken
/// `docs/issues/…` ref whose file had moved to `docs/issues/archive/`.
///
/// Adding `CHANGELOG.md` is only safe alongside `cap_released_history` — a shipped
/// release section names paths that were correct at that version, and correcting
/// them would falsify what the release shipped. See that function.
pub const DEFAULT_AUDIT_GLOBS: &[&str] = &[
    "docs/**/*.md",
    "CLAUDE.md",
    "**/CLAUDE.md",
    "**/README.md",
    "CHANGELOG.md",
    "CONTRIBUTING.md",
];

/// The `fail_on` values `build_response` actually honors — the single source of
/// truth for the CLI's `--fail-on` value set, so the two cannot drift.
///
/// They drifted once: the engine gained `med` and `low` on 2026-07-05
/// (`docs/issues/archive/2026-07-05-audit-doc-refs-fail-on-doc-mismatch.md`),
/// and the CLI went on refusing both — with help text citing the already-fixed
/// bug as the reason, which is the worst form of stale doc because it reads as
/// a live pointer. `fail_on_values_are_exactly_what_build_response_honors`
/// pins both directions.
///
/// `any` is a pre-existing undocumented alias for `low`, kept so no existing
/// caller's behavior changes.
pub const FAIL_ON_VALUES: [&str; 5] = ["high", "med", "low", "any", "never"];

/// Source files whose **documentation nodes** join the default scan.
///
/// Citations live in code — `// see docs/issues/….md` — and were invisible for
/// the project's whole life because the include set was markdown. Measured
/// 2026-08-15: 111 unique bug files cited from 94 `.rs` files, 95 of them
/// pointing at a path archived out from under the comment. See SD-1 in
/// docs/trackers/archive/structural-debt-refactor.md.
///
/// One extension per grammar codescout vendors, and no more: a language with
/// no grammar cannot have its comments found, so listing it would add walk
/// cost for a guaranteed zero. `ignore::WalkBuilder` honours `.gitignore`, so
/// vendored trees (`node_modules`, `target`) never reach this.
///
/// These are matched by the SAME include/exclude machinery as the markdown
/// globs; what makes a source file behave differently is the per-file branch
/// in `call`, which routes anything with a tree-sitter grammar through
/// `scan_code_comments` instead of parsing it whole.
pub const DEFAULT_AUDIT_CODE_GLOBS: &[&str] = &[
    "**/*.rs",
    "**/*.py",
    "**/*.go",
    "**/*.ts",
    "**/*.tsx",
    "**/*.js",
    "**/*.jsx",
    "**/*.java",
    "**/*.kt",
    "**/*.kts",
    "**/*.sh",
    "**/*.bash",
    "**/*.html",
    "**/*.css",
    "**/*.scss",
    "**/*.less",
];

/// Patterns matched against rel paths AFTER the include set. Matching files
/// are dropped from the scan. Used to exclude content that IS path-shaped
/// markdown but represents reader-side references (agent-onboarding docs
/// describe files in the *reader's* repo, not codescout's) which would only
/// produce noise. Applied only when `paths` is left as the default — an
/// explicit `paths` argument is honoured verbatim so callers can opt back
/// into auditing excluded subtrees on demand. See H-6 (C) in
/// docs/trackers/codescout-usage-hookify.md.
///
/// `docs/lessons/**` joins for the same reason one layer out: a lessons
/// retrospective records what using codescout on *another* project taught us, so
/// every path it cites belongs to that project's tree. Resolving them here is a
/// category error, not drift — one such file supplied 28 of 50 high-severity
/// findings on 2026-08-06, every one of them correct prose
/// (`src/pc_kb/corpus.py`, `docs/trackers/mrv-chat-watch/**`, …). See
/// docs/issues/archive/2026-08-06-docs-ref-drift-backlog-across-eleven-subdirs.md.
///
/// The `src/prompts` payload files are agent-facing instruction text whose
/// example paths (`src/foo.rs`, `docs/plans/foo.md`, `docs/trackers/foo.md`)
/// are teaching placeholders, not citations — 26 broken refs, 9 of them high,
/// measured 2026-08-08. They are already silent today only because no entry in
/// `DEFAULT_AUDIT_GLOBS` happens to reach them; listing them here turns an
/// accident of the include set into a decision, so widening the globs later
/// cannot pull the placeholders into the gate.
///
/// `src/prompts/README.md` is deliberately NOT excluded, which is why the
/// payloads are enumerated rather than matched with `src/prompts/**`. It is the
/// one file in that directory whose refs are real citations to real codescout
/// files (28 refs, 24 resolved, 0 high), and `**/README.md` already scans it —
/// excluding the subtree wholesale would drop live coverage in order to
/// document a silence that never covered this file. `globset` has no negation,
/// so a broad pattern plus a carve-out is not expressible.
///
/// `docs/evals/data/*/runs/**` holds captured model output: each review transcript
/// is the text a reviewer wrote, kept byte-identical because an LLM judge re-scores
/// it. Its links point into the worktree the run used, which is deleted afterwards,
/// so every one is `missing` by construction. 242 high findings in 14 of the 24
/// transcripts under `2026-09-24-review-model-vs-context/runs/`, measured
/// 2026-09-24, redded CI. Fencing or rewriting them would change the judge's input.
/// The eval's README and write-up sit outside `runs/` and stay scanned. `*` crosses
/// `/` under `Glob::new`'s defaults, so a `runs/` at any depth below `data/` is
/// excluded; that directory was the only one when this was added.
///
/// `docs/boxes/context-engineering/composition/files/**` holds the box text files the build
/// assembles into the prompt surfaces: prompt payloads like `src/prompts/guides/**`, not citations.
pub const DEFAULT_AUDIT_EXCLUDES: &[&str] = &[
    "docs/agents/**",
    "docs/lessons/**",
    "docs/evals/data/*/runs/**",
    "docs/boxes/context-engineering/composition/files/**",
    "src/prompts/guides/**",
    "src/prompts/source.md",
    "src/prompts/memory-templates.md",
    "src/prompts/workspace_onboarding_prompt.md",
];

// cap-class: RESULT_CAP audit_doc_refs.files — probed
pub const MAX_FILES_DEFAULT: usize = 10_000;

/// Cap on files walked into the basename index — typical projects (1k–10k files)
/// fit comfortably. Past it the index is a prefix, and a bare-basename miss is
/// reported `Unknown`, never `Missing` (see `build_basename_index`). Override with
/// `LIBRARIAN_AUDIT_MAX_INDEXED_FILES`.
// cap-class: RESULT_CAP audit_doc_refs.basename_index — probed
pub const MAX_INDEXED_FILES_DEFAULT: usize = 50_000;

/// For each of `ids`, the path among `rels` (forward slashes, relative to a checkout root) whose
/// legacy artifact id it is: `artifact_id_from_abs(<root>/<rel>)` for one of `roots`. An id no
/// path of `rels` gives under any root is left out. A 16-hex id is a hash of an absolute path, so
/// this is the one way to name the document it stands for (K7). `name_legacy_ids` passes the
/// tracked Markdown paths of the session's checkout; the derived `link_scan` report passes the
/// index's documents. Both pass the session's git root and, in a linked worktree, its main
/// checkout, whose paths the prose's ids were minted at.
pub(crate) fn rel_paths_of_ids<'a>(
    roots: &[&std::path::Path],
    rels: impl IntoIterator<Item = &'a str>,
    ids: &std::collections::BTreeSet<&str>,
) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for rel in rels {
        for root in roots {
            let id = crate::librarian::ids::artifact_id_from_abs(&root.join(rel));
            if ids.contains(id.as_str()) {
                out.entry(id).or_insert_with(|| rel.to_owned());
            }
        }
    }
    out
}

/// The tracked Markdown paths of the checkout at `git_root` (its git index, forward slashes):
/// the documents a legacy id can name, read without opening the derived index. Empty when the
/// index cannot be read.
fn tracked_markdown(git_root: &std::path::Path) -> Vec<String> {
    let Ok(index) = git2::Repository::open(git_root).and_then(|repo| repo.index()) else {
        return Vec::new();
    };
    index
        .iter()
        .filter_map(|entry| String::from_utf8(entry.path).ok())
        .filter(|path| path.ends_with(".md"))
        .collect()
}

pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let max_indexed = std::env::var("LIBRARIAN_AUDIT_MAX_INDEXED_FILES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(MAX_INDEXED_FILES_DEFAULT);
    call_with_index_cap(ctx, args, max_indexed).await
}

/// `call` with the basename-index cap supplied rather than read from the environment, so a
/// test can drive the cap without `set_var` (UB in a parallel test binary).
async fn call_with_index_cap(
    ctx: &ToolContext,
    args: Value,
    max_indexed_files: usize,
) -> Result<Value> {
    let args: AuditArgs = serde_json::from_value(args).map_err(|e| {
        LibrarianRecoverableError::with_hint(
            format!("audit_doc_refs: bad args: {e}"),
            "see librarian(action=\"audit_doc_refs\") input schema",
        )
    })?;

    if let Some(scope) = args.scope.as_deref() {
        if scope != "project" {
            return Err(LibrarianRecoverableError::with_hint(
                "audit_doc_refs is project-scoped in v1",
                "call from within the target project, or omit `scope`",
            ));
        }
    }

    // A 16-hex citation is linted as a legacy form of the derived index (E4d-R7, K7). A context
    // with no checkout that has opted in is refused here.
    let project = super::derived_checkout_for_read(ctx)?;
    let repo_root = project.abs_path.clone();

    let (globs, excludes): (Vec<String>, Vec<String>) = match args.paths.clone() {
        Some(p) => (p, Vec::new()),
        None => (
            DEFAULT_AUDIT_GLOBS
                .iter()
                .chain(DEFAULT_AUDIT_CODE_GLOBS.iter())
                .map(|s| s.to_string())
                .collect(),
            DEFAULT_AUDIT_EXCLUDES
                .iter()
                .map(|s| s.to_string())
                .collect(),
        ),
    };

    let files = collect_markdown_files(&repo_root, &globs, &excludes)?;

    let max_files = std::env::var("LIBRARIAN_AUDIT_MAX_FILES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(MAX_FILES_DEFAULT);
    enforce_file_cap(files.len(), max_files)?;

    let memory_globs: Vec<_> = severity::DEFAULT_MEMORY_GLOBS
        .iter()
        .map(|g| globset::Glob::new(g).unwrap())
        .collect();

    let (basename_index, basename_index_truncated) =
        build_basename_index(&repo_root, max_indexed_files);
    // The matcher is only half the answer — see `build_tracked_dirs`. Building the
    // index set only when a `.gitignore` exists keeps the git open off the path of
    // repos that have none.
    let gitignore = build_gitignore(&repo_root).map(|matcher| resolver::TrackedIgnore {
        tracked_dirs: build_tracked_dirs(&repo_root),
        matcher,
    });

    let resolve_ctx = resolver::ResolveCtx {
        repo_root: &repo_root,
        memory_globs: &memory_globs,
        lsp: Some(ctx.lsp.clone()),
        degraded_languages: Default::default(),
        basename_index,
        basename_index_truncated,
        gitignore,
    };

    let mut all_findings: Vec<Finding> = Vec::new();
    let mut all_warnings: Vec<ParseWarning> = Vec::new();
    // The loop below is synchronous. Within it, a file's symbols are fetched from the language
    // server once however many references point into that file.
    let _doc_symbols = resolver::DocSymbolMemoScope::begin();
    // Every scanned file is read through the read door, judged against the repository root.
    let door = crate::librarian::read_door::ReadDoor::new(vec![repo_root.clone()]);

    for md in &files {
        let text = door.text(md).unwrap_or_default();
        let rel = md
            .strip_prefix(&repo_root)
            .unwrap_or(md.as_path())
            .to_path_buf();

        // A file codescout has a grammar for is scanned through its
        // DOCUMENTATION NODES ONLY, never whole. `detect_language` alone is not
        // the test — it answers `Some("markdown")` for `.md` — so the
        // discriminator is "has a tree-sitter grammar", which markdown does not.
        //
        // Whole-file parsing of source is not merely noisy, it is meaningless:
        // handing `.rs` to the markdown parser yields 33,105 "refs" because it
        // reads `tokio::sync::Semaphore` as a link. This branch is also what
        // makes an explicit `paths=["src/**/*.rs"]` argument behave sanely
        // rather than reporting that garbage.
        let grammar_lang =
            crate::ast::detect_language(md).filter(|l| crate::ast::get_ts_language(l).is_some());
        if let Some(language) = grammar_lang {
            all_findings.extend(scan_code_comments(&text, language, &rel, &resolve_ctx));
            continue;
        }

        // Computed per file, not per ref: a changelog has one boundary and the
        // scan is line-ordered anyway.
        let history_from = severity::released_history_boundary(&text, &rel);
        // Markdown has no language, and `DottedModules` is exactly what the
        // classifier did before `PathSyntax` existed — this surface's verdicts
        // are deliberately unchanged.
        let (cands, warns) = parser::parse_refs(&text, &rel, parser::PathSyntax::DottedModules);
        for c in cands {
            let mut r = resolver::resolve_ref(&c, &resolve_ctx);
            let (sev, reason) = severity::cap_released_history(
                r.verdict,
                c.md_line,
                history_from,
                r.severity,
                r.severity_reason,
            );
            r.severity = sev;
            r.severity_reason = reason;
            all_findings.push(Finding {
                candidate: c,
                resolution: r,
            });
        }
        all_warnings.extend(warns);
    }
    // Free the memo here, on the thread that filled it, not at the end of the function.
    drop(_doc_symbols);

    name_legacy_ids(project, &mut all_findings).await;

    // Split the (language, cause) pairs into the two shapes the surfaces want: the flat
    // language list the tracker template renders, and the per-language cause map that
    // makes `degraded` actionable — `lsp_behind_index` means re-running helps, `no_server`
    // means it will not.
    let degradation = {
        let pairs = resolve_ctx.degraded_languages.borrow();
        let mut causes: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for (lang, cause) in pairs.iter() {
            causes
                .entry(lang.clone())
                .or_default()
                .push(cause.as_str().to_string());
        }
        for v in causes.values_mut() {
            v.sort();
            v.dedup();
        }
        // The map is already keyed by language and BTreeMap-ordered, so the flat list
        // comes out sorted and deduplicated for free.
        Degradation {
            languages: causes.keys().cloned().collect(),
            causes,
            basename_index_truncated: resolve_ctx.basename_index_truncated,
        }
    };

    let mut response = build_response(
        &all_findings,
        &all_warnings,
        &degradation,
        files.len(),
        &args.fail_on,
    )?;
    // The baseline changes the exit code only: every finding stays in the report.
    if let Some(rel) = args.baseline.as_deref() {
        let path = repo_root.join(rel);
        if args.write_baseline {
            let at = findings_at_threshold(&all_findings, &args.fail_on);
            // The write door judges the path as the read door below does: a link leaf, a path
            // that leaves the project and an unwritable file are refused, and the replace is atomic.
            crate::librarian::util::write_catalogued_file(
                std::slice::from_ref(&repo_root),
                &path,
                Baseline::render(&at),
            )
            .map_err(|e| {
                LibrarianRecoverableError::with_hint(
                    format!("audit_doc_refs: cannot write the baseline `{rel}`: {e:#}"),
                    "pass a path inside the project that you can write",
                )
            })?;
            response["exit_code"] = json!(0);
            response["baseline_written"] = json!({ "path": rel, "findings": at.len() });
        } else {
            let text = door.text(&path).map_err(|e| {
                if e.is_refusal() {
                    return e.into_anyhow();
                }
                LibrarianRecoverableError::with_hint(
                    format!("audit_doc_refs: cannot read the baseline `{rel}`: {e}"),
                    "create it with --baseline <file> --write-baseline",
                )
            })?;
            let baseline = Baseline::parse(&text);
            response["exit_code"] = json!(exit_code_for(&all_findings, &args.fail_on, &baseline)?);
            response["baselined"] =
                json!(all_findings.iter().filter(|f| baseline.holds(f)).count());
        }
    } else if args.write_baseline {
        return Err(LibrarianRecoverableError::with_hint(
            "audit_doc_refs: --write-baseline needs --baseline <file>".to_string(),
            "pass the file to write with --baseline",
        ));
    }
    Ok(response)
}
/// Give each `LegacyId` finding whose id names a document of this checkout the `[[key]]` form of
/// that document, in `notes` (E4d-R7, K7).
///
/// The id is the hash of a path ([`rel_paths_of_ids`] over the checkout's tracked Markdown, at
/// the git root and, in a linked worktree, at its main checkout); the derived index names its
/// key. The index is opened only when some finding's id names a tracked path: an id minted at
/// another path (CI's case, or a file since moved) has no document to name, so a run with none
/// of the other kind opens no index. A document outside this checkout, one the index gives no
/// key, or one whose key another document also holds keeps the plain remedy.
///
/// Best effort, and that is the contract: the finding is already `LegacyId`, `Low`, and resolved,
/// and a failed index read must not fail the audit over a hint. The cause is logged at `warn`.
async fn name_legacy_ids(
    project: &crate::librarian::current_project::CurrentProject,
    findings: &mut [Finding],
) {
    use std::collections::{BTreeSet, HashMap};

    let ids: BTreeSet<&str> = findings
        .iter()
        .filter(|f| f.resolution.verdict == Verdict::LegacyId)
        .map(|f| f.candidate.raw_ref.as_str())
        .collect();
    if ids.is_empty() {
        return;
    }

    // id -> the document's path below the git root, for the ids that name one in this checkout.
    let tracked = tracked_markdown(&project.git_root);
    let roots: Vec<&std::path::Path> = std::iter::once(project.git_root.as_path())
        .chain(project.main_root.as_deref())
        .collect();
    let rel_of: HashMap<String, String> =
        rel_paths_of_ids(&roots, tracked.iter().map(String::as_str), &ids);
    if rel_of.is_empty() {
        return;
    }

    let rels: Vec<String> = rel_of
        .values()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .cloned()
        .collect();
    let keys = super::get_derived::read_fresh(project, move |fresh| {
        // A key another document also holds names neither document alone: such a document keeps
        // the plain remedy, as `link_scan` gives it no `cite_as` and `NodeNames` no key.
        let shared = crate::librarian::derived::query::shared_keys(&fresh.conn)?;
        let mut keys: HashMap<String, String> = HashMap::new();
        for rel in rels {
            if let Some(key) = crate::librarian::derived::query::document_at(&fresh.conn, &rel)?
                .and_then(|d| d.key)
                .filter(|key| !shared.contains(key))
            {
                keys.insert(rel, key);
            }
        }
        Ok(keys)
    })
    .await;
    let keys = match keys {
        Ok(keys) => keys,
        Err(e) => {
            tracing::warn!("audit_doc_refs: the legacy ids' keys were not read: {e:#}");
            return;
        }
    };

    for f in findings
        .iter_mut()
        .filter(|f| f.resolution.verdict == Verdict::LegacyId)
    {
        if let Some(key) = rel_of
            .get(&f.candidate.raw_ref)
            .and_then(|rel| keys.get(rel))
        {
            f.resolution.notes = Some(resolver::legacy_id_note(key));
        }
    }
}

/// Walk `repo_root` and build a basename → relative-paths index for the
/// audit resolver's basename-fallback path.
///
/// `ignore::WalkBuilder` honours `.gitignore` so generated artefacts
/// (`target/`, `node_modules/`, `.venv/`) are skipped naturally. A hard cap
/// (`max_files`) keeps a runaway monorepo from blowing up the audit's runtime;
/// once it is hit we stop indexing.
///
/// The second tuple element is `true` when the walk reached a file it did not
/// index — the index is then a prefix, and a basename absent from it means
/// "not reached", not "does not exist". The resolver must not turn such a miss
/// into a `Verdict::Missing` (`resolver::try_basename_fallback` reports
/// `Unknown` instead). A walk that ends exactly at the cap, or whose trailing
/// entries are directories, is complete (`false`).
///
/// Walk ERRORS are skipped (`flatten`), not counted as truncation. That is sound only
/// because `collect_markdown_files` walks the same tree with the same ignore defaults and
/// `?`-propagates a walk error first, so an unreadable directory aborts the whole audit
/// before this function runs (verified 2026-10-17 with a mode-000 subdirectory). If the
/// two walks ever diverge, this skip becomes a silent un-indexed tail again.
fn build_basename_index(
    repo_root: &std::path::Path,
    max_files: usize,
) -> (
    std::collections::HashMap<String, Vec<std::path::PathBuf>>,
    bool,
) {
    let mut index: std::collections::HashMap<String, Vec<std::path::PathBuf>> =
        std::collections::HashMap::new();
    let walker = ignore::WalkBuilder::new(repo_root)
        .hidden(true)
        .git_ignore(true)
        // Sorted, so the indexed prefix of a capped walk is the same on every machine and
        // filesystem. Unsorted, readdir order decided WHICH files fell in the un-indexed tail.
        .sort_by_file_name(|a, b| a.cmp(b))
        .build();

    let mut count = 0usize;
    let mut truncated = false;
    for entry in walker.flatten() {
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if count >= max_files {
            truncated = true;
            break;
        }
        let rel = path.strip_prefix(repo_root).unwrap_or(path).to_path_buf();
        index.entry(name.to_string()).or_default().push(rel);
        count += 1;
    }
    (index, truncated)
}
/// Compile the repo-root `.gitignore` for the gitignored-path severity cap.
///
/// Thin alias over [`crate::util::gitignore::build_root_gitignore`], which carries
/// the root-file-only rationale and the failure policy. Shared with
/// `memory::anchors`, whose remedy differs — it refuses to record an ignored path
/// rather than capping a finding about one — but whose question is the same.
fn build_gitignore(repo_root: &std::path::Path) -> Option<ignore::gitignore::Gitignore> {
    crate::util::gitignore::build_root_gitignore(repo_root)
}

/// Forward-slash relative directories holding at least one file in git's index —
/// every ancestor included — plus `""` for the repo root.
///
/// `.gitignore` has no effect on paths already tracked, so the matcher alone cannot
/// answer "would git ever track this"; see `resolver::is_gitignored`, which needs both
/// halves. `/.github/` is ignored in this repo while five files beneath it are tracked.
///
/// `Repository::open` rather than `discover`, deliberately: the set must be keyed to
/// the same root the matcher was built for, and `discover` could walk up to an
/// enclosing repo whose index paths would not line up with `repo_root`.
/// Any failure yields an empty set and falls back to the matcher alone, as in
/// `build_gitignore`.
///
/// Keys are `String`, not `PathBuf`: git index paths are always forward-slash, and so
/// are the doc refs they get compared against, whereas `PathBuf` equality on Windows
/// would not equate the two separator forms.
fn build_tracked_dirs(repo_root: &std::path::Path) -> std::collections::HashSet<String> {
    let mut dirs = std::collections::HashSet::new();
    let Ok(repo) = git2::Repository::open(repo_root) else {
        return dirs;
    };
    let Ok(index) = repo.index() else {
        return dirs;
    };
    for entry in index.iter() {
        let Ok(rel) = std::str::from_utf8(&entry.path) else {
            continue;
        };
        // Anything tracked at all makes the repo root a tracked directory.
        dirs.insert(String::new());
        let mut cur = rel;
        while let Some((parent, _)) = cur.rsplit_once('/') {
            // Already present means its ancestors are too — every chain walks to the
            // root — so there is nothing left to add above this point.
            if !dirs.insert(parent.to_string()) {
                break;
            }
            cur = parent;
        }
    }
    dirs
}

/// Refuse a glob that matched more files than the cap allows.
///
/// Pure — takes the count and the cap rather than reading `LIBRARIAN_AUDIT_MAX_FILES`
/// itself, so the "glob explosion is RECOVERABLE, not a hard failure" contract can be
/// tested without `set_var`. See
/// `docs/issues/archive/2026-07-13-test-env-access-ub-nonserial-writers-race-build-tool-context.md`.
fn enforce_file_cap(file_count: usize, max_files: usize) -> Result<()> {
    if file_count > max_files {
        return Err(LibrarianRecoverableError::with_hint(
            format!("audit_doc_refs: glob matched {file_count} files (cap {max_files})"),
            "tighten `paths` glob or set LIBRARIAN_AUDIT_MAX_FILES",
        ));
    }
    Ok(())
}

/// Scan one source file's documentation nodes for citations.
///
/// The pipeline below the text source is unchanged — the same `parse_refs`,
/// the same `resolve_ref`. Only two things differ from the markdown path, and
/// both are deliberate:
///
/// 1. **Line offsetting.** `parse_refs` numbers lines from the start of the
///    text it is given, which here is one comment, not the file. The ref's
///    line is rebased onto the file so a finding points where a reader can go.
/// 2. **Severity is forced to `Med`.** A citation rotting inside a comment is
///    real drift and should be visible, but it must not gate CI at
///    `--fail-on high` — a contributor who archives a bug file should not
///    break the build for everyone via a comment they never touched. Promote
///    to full severity later if the surface earns it; that is a policy change
///    worth making on evidence rather than on the first day.
///
/// `released_history_boundary` is deliberately NOT applied: it exists to stop
/// a shipped CHANGELOG section being "corrected" into falsehood, and source
/// comments carry no release history.
fn scan_code_comments(
    text: &str,
    language: &str,
    rel: &std::path::Path,
    resolve_ctx: &resolver::ResolveCtx,
) -> Vec<Finding> {
    let mut out = Vec::new();
    // The one thing classification needs from the language: whether a dotted
    // token like `a.b.c` can be a module path at all. See `PathSyntax`.
    let syntax = parser::PathSyntax::for_language(Some(language));
    for block in code_comments::extract_comments(text, language) {
        // Warnings are dropped rather than collected: they describe markdown
        // fence structure, and a comment is a fragment, so every one would be
        // an artefact of slicing rather than a fact about the file.
        let (mut cands, _warns) = parser::parse_refs(&block.text, rel, syntax);
        // Prose too — see `parse_prose_refs`. Only 140 of this repo's 699
        // in-source citations are backticked, so code spans alone would see a
        // fifth of them. Deduped on (line, raw_ref) because a path that IS
        // backticked is found by both passes and must be reported once.
        let seen: std::collections::HashSet<(u32, String)> = cands
            .iter()
            .map(|c| (c.md_line, c.raw_ref.clone()))
            .collect();
        cands.extend(
            parser::parse_prose_refs(&block.text, rel, syntax)
                .into_iter()
                .filter(|c| !seen.contains(&(c.md_line, c.raw_ref.clone()))),
        );
        for mut c in cands {
            c.md_line = block.line + c.md_line.saturating_sub(1);
            let mut r = resolver::resolve_ref(&c, resolve_ctx);
            let (sev, reason) = severity::cap_code_comment(r.severity, r.severity_reason);
            r.severity = sev;
            r.severity_reason = reason;
            out.push(Finding {
                candidate: c,
                resolution: r,
            });
        }
    }
    out
}

fn collect_markdown_files(
    root: &std::path::Path,
    globs: &[String],
    excludes: &[String],
) -> Result<Vec<std::path::PathBuf>> {
    use ignore::WalkBuilder;
    let mut include_builder = globset::GlobSetBuilder::new();
    for g in globs {
        include_builder.add(globset::Glob::new(g).map_err(|e| {
            LibrarianRecoverableError::with_hint(format!("bad glob {g}: {e}"), "fix glob syntax")
        })?);
    }
    let include_set = include_builder.build()?;

    let mut exclude_builder = globset::GlobSetBuilder::new();
    for g in excludes {
        exclude_builder.add(globset::Glob::new(g).map_err(|e| {
            LibrarianRecoverableError::with_hint(
                format!("bad exclude glob {g}: {e}"),
                "fix glob syntax",
            )
        })?);
    }
    let exclude_set = exclude_builder.build()?;

    let mut out = Vec::new();
    for entry in WalkBuilder::new(root).build() {
        let entry = entry?;
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let rel = entry.path().strip_prefix(root).unwrap_or(entry.path());
        if include_set.is_match(rel) && !exclude_set.is_match(rel) {
            out.push(entry.path().to_path_buf());
        }
    }
    Ok(out)
}

/// Which summary counter a verdict contributes to.
///
/// `bucket`'s match is deliberately **exhaustive** — no `_` arm — so adding a `Verdict`
/// variant is a compile error until it has been bucketed. The three counters used to be
/// three independent filters covering 7 of the 10 variants, which left
/// `ResolvedBasename`, `AmbiguousBasename` and `External` in none of them: `n_refs_found`
/// (itself only `findings.len()`) did not equal their sum, and 2,426 of 47,094 refs on
/// this repo were invisible in the summary. A test can *assert* a partition; an
/// exhaustive match **is** one.
#[derive(PartialEq, Eq, Debug, Clone, Copy)]
enum Bucket {
    /// The doc's claim holds — the reference points at something real.
    Resolved,
    /// Actionable: a reader following this lands nowhere useful.
    Broken,
    /// The resolver could not form an opinion. Evidence for neither side.
    Unknown,
}

/// The single definition of "did this reference resolve", used by the summary counters,
/// the display ranking, and the exit code alike. Those were three separate `matches!`
/// expressions and they did not agree.
fn bucket(verdict: Verdict) -> Bucket {
    match verdict {
        // `ResolvedBasename` sits here by decision (2026-08-07). It IS a successful
        // resolution: the audit found exactly one file with that basename and says which
        // one in `notes`, and `docs/RELEASE.md` step 5 already describes it as OK.
        // Counting it as unresolved made `--fail-on low`/`any` exit 1 on a working
        // reference — 3 of 44 findings on `docs/RELEASE.md` alone.
        Verdict::Resolved | Verdict::ResolvedBasename | Verdict::External => Bucket::Resolved,
        // `LegacyId` sits here by decision (E4d-R7). A hex id on the derived path is the old
        // identity of a document that exists, a form to migrate to `[[key]]`, not a reader
        // landing nowhere. `--fail-on` reads this bucket, so it never counts, whatever band
        // the finding carries.
        Verdict::LegacyId => Bucket::Resolved,
        // `AmbiguousBasename` is a doc defect the author fixes by adding a path prefix,
        // and `default_severity` already bands it `Med` alongside every other verdict
        // here — so this is where it was implicitly grouped all along.
        Verdict::Missing
        | Verdict::FileMissing
        | Verdict::SymbolMissing
        | Verdict::LineOob
        | Verdict::AnchorMissing
        | Verdict::AmbiguousBasename => Bucket::Broken,
        Verdict::Unknown => Bucket::Unknown,
    }
}

/// Findings a team accepts for now, so `--fail-on` trips on a NEW finding only.
///
/// The file holds one `<md_file><TAB><reference>` line per accepted finding; blank lines and
/// lines that start with `#` are ignored. The key leaves out the line number, so an edit above a
/// finding does not make it new. Same model as a lint baseline.
#[derive(Debug, Default)]
pub(crate) struct Baseline(std::collections::HashSet<(String, String)>);

impl Baseline {
    pub(crate) fn parse(text: &str) -> Self {
        let keys = text
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .filter_map(|l| l.split_once('\t'))
            .map(|(file, reference)| (file.to_string(), reference.to_string()))
            .collect();
        Baseline(keys)
    }

    /// `raw_ref` of a `file:line` finding carries the line; the key does not.
    fn key(f: &Finding) -> (String, String) {
        let raw = f.candidate.raw_ref.as_str();
        let stem = match raw.rsplit_once(':') {
            Some((head, tail))
                if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit() || c == '-') =>
            {
                head
            }
            _ => raw,
        };
        (f.candidate.md_file.clone(), stem.to_string())
    }

    pub(crate) fn holds(&self, f: &Finding) -> bool {
        self.0.contains(&Self::key(f))
    }

    /// The file text that accepts every finding in `findings`, sorted and without duplicates.
    pub(crate) fn render(findings: &[&Finding]) -> String {
        let keys: std::collections::BTreeSet<(String, String)> =
            findings.iter().map(|f| Self::key(f)).collect();
        let mut out = String::from(
            "# audit-doc-refs baseline: findings accepted for now. One `file<TAB>reference` per line.\n\
             # Remove a line when its finding is fixed. Regenerate with --write-baseline.\n",
        );
        for (file, reference) in keys {
            out.push_str(&format!("{file}\t{reference}\n"));
        }
        out
    }
}

/// Whether a finding counts toward a `fail_on` threshold: it did not resolve, and the baseline
/// does not hold it. Returns its severity when it counts.
fn counting_severity(f: &Finding, baseline: &Baseline) -> Option<Severity> {
    if bucket(f.resolution.verdict) == Bucket::Resolved || baseline.holds(f) {
        None
    } else {
        Some(f.resolution.severity)
    }
}

/// The exit code of a run: 1 when some finding the baseline does not hold reaches the
/// `fail_on` threshold. Shares `bucket` with the counters and the ranking, which were three
/// separate `matches!` expressions that disagreed: `ResolvedBasename` was exempt from neither,
/// so `--fail-on low`/`any` exited 1 on a successful basename resolution that
/// `docs/RELEASE.md` step 5 calls OK.
fn exit_code_for(findings: &[Finding], fail_on: &str, baseline: &Baseline) -> Result<i32> {
    let counts = |f: &Finding| counting_severity(f, baseline);
    Ok(match fail_on {
        "never" => 0,
        "high" => findings.iter().any(|f| counts(f) == Some(Severity::High)) as i32,
        "med" => findings
            .iter()
            .any(|f| matches!(counts(f), Some(Severity::High) | Some(Severity::Med)))
            as i32,
        // "any" is an undocumented pre-existing alias for "low" — kept so no
        // existing caller's behavior silently changes.
        "low" | "any" => findings.iter().any(|f| counts(f).is_some()) as i32,
        other => {
            return Err(LibrarianRecoverableError::with_hint(
                format!("audit_doc_refs: unknown fail_on value `{other}`"),
                "valid values: high | med | low | never",
            ));
        }
    })
}

/// The findings that reach the `fail_on` threshold, for `--write-baseline`.
fn findings_at_threshold<'a>(findings: &'a [Finding], fail_on: &str) -> Vec<&'a Finding> {
    let none = Baseline::default();
    findings
        .iter()
        .filter(|f| {
            matches!(
                (counting_severity(f, &none), fail_on),
                (Some(Severity::High), "high" | "med" | "low" | "any")
                    | (Some(Severity::Med), "med" | "low" | "any")
                    | (Some(_), "low" | "any")
            )
        })
        .collect()
}

fn build_response(
    findings: &[Finding],
    warnings: &[ParseWarning],
    degradation: &Degradation,
    n_files: usize,
    fail_on: &str,
) -> Result<Value> {
    let cap = 50;
    let total = findings.len();
    // Show the findings that DRIVE the exit code first. Plain `take(50)` in scan
    // order fronted the list with *resolved* refs, so a `--fail-on high` run could
    // exit 1 while every one of the 50 shown findings was `resolved`/`low` — a gate
    // that reports failure and hides the cause. Ranking by (unresolved, severity)
    // makes the output self-explaining; the exit code itself still considers every
    // finding, so this changes presentation only. Stable sort, so scan order is
    // preserved within a rank.
    // See docs/issues/archive/2026-08-06-audit-doc-refs-gate-hides-its-own-cause.md
    let mut ranked: Vec<&Finding> = findings.iter().collect();
    ranked.sort_by_key(|f| {
        let resolved = bucket(f.resolution.verdict) == Bucket::Resolved;
        let sev = match f.resolution.severity {
            Severity::High => 0u8,
            Severity::Med => 1,
            Severity::Low => 2,
        };
        (resolved, sev)
    });
    let shown_findings: Vec<_> = ranked
        .iter()
        .take(cap)
        .map(|f| finding_to_json(f))
        .collect();

    let overflow = if total > cap {
        let mut by_file: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for f in findings {
            *by_file.entry(f.candidate.md_file.clone()).or_insert(0) += 1;
        }
        let file = &ranked[cap].candidate.md_file;
        let hint = if by_file.len() == 1 {
            format!(
                "All findings are in one file. Inspect its references with read_file(path={})",
                json!(file)
            )
        } else {
            format!(
                "See overflow.by_file for counts. Focus on the first omitted finding's file with paths={}",
                json!([literal_audit_glob(file)])
            )
        };
        json!({
            "shown": cap,
            "total": total,
            "by_file": by_file,
            "hint": hint,
        })
    } else {
        Value::Null
    };

    // These three now PARTITION `findings`, so `n_refs_found` == their sum by
    // construction. Asserted by `summary_counters_partition_every_verdict`.
    let count_in = |b: Bucket| {
        findings
            .iter()
            .filter(|f| bucket(f.resolution.verdict) == b)
            .count()
    };
    let n_broken = count_in(Bucket::Broken);
    let n_unknown = count_in(Bucket::Unknown);
    let n_resolved = count_in(Bucket::Resolved);

    // A finding "counts" toward a fail_on threshold unless it RESOLVED, regardless of the
    // severity it carries. Shares `bucket` with the counters and the ranking above, which
    // were three separate `matches!` expressions that disagreed: `ResolvedBasename` was
    // exempt from neither, so `--fail-on low`/`any` exited 1 on a successful basename
    // resolution that `docs/RELEASE.md` step 5 calls OK.
    let exit_code = exit_code_for(findings, fail_on, &Baseline::default())?;

    // A legend for the reasons THIS run used, not for the whole enum. `severity_reason`
    // names the branch that fired; it does not say whether the finding is the reader's
    // problem, and learning that meant reading thirteen literals across two producers.
    // Derived from the shown findings so the legend stays proportional to the report —
    // dumping `SeverityReason::ALL` would hand back documentation to filter instead of
    // an answer.
    let severity_legend: serde_json::Map<String, Value> = shown_findings
        .iter()
        .filter_map(|f| f.get("severity_reason").and_then(|r| r.as_str()))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .filter_map(|name| {
            SeverityReason::ALL
                .iter()
                .find(|r| r.as_str() == name)
                .map(|r| (name.to_string(), json!(r.explain())))
        })
        .collect();

    Ok(json!({
        "n_files_scanned": n_files,
        "n_refs_found": findings.len(),
        "n_refs_resolved": n_resolved,
        "n_refs_broken": n_broken,
        "n_refs_unknown": n_unknown,
        // Keep the response fields for callers of the read-only audit.
        "tracker_id": Value::Null,
        "tracker_path": Value::Null,
        "findings": shown_findings,
        "severity_legend": severity_legend,
        "overflow": overflow,
        "parse_warnings": warnings,
        "scan_meta": {
            "degraded": degradation.is_degraded(),
            // Was `lsp_languages_offline`. The old key asserted "offline" about a server
            // the `lsp_behind_index` branch had just measured as ANSWERING — and a reader
            // acted on it, discarding a sound scan. `degraded_causes` carries the
            // distinction the flat list threw away.
            "lsp_languages_degraded": degradation.languages,
            "degraded_causes": degradation.causes,
            // True when the basename index stopped at its file cap: a bare-basename ref
            // that found nothing is then `unknown` ("not reached"), never `missing`.
            "basename_index_truncated": degradation.basename_index_truncated,
        },
        "exit_code": exit_code,
    }))
}

/// Quote a file name for `paths`, whose values are globs.
fn literal_audit_glob(path: &str) -> String {
    let mut glob = String::with_capacity(path.len());
    for character in path.chars() {
        match character {
            '[' | ']' | '{' | '}' | '*' | '?' => {
                glob.push('[');
                glob.push(character);
                glob.push(']');
            }
            '\\' if std::path::is_separator(character) => glob.push('/'),
            '\\' => glob.push_str(r"\\"),
            _ => glob.push(character),
        }
    }
    glob
}

fn finding_to_json(f: &Finding) -> Value {
    json!({
        "n": Value::Null,
        "md_file": f.candidate.md_file,
        "md_line": f.candidate.md_line,
        "raw_ref": f.candidate.raw_ref,
        "ref_kind": f.candidate.ref_kind,
        "verdict": f.resolution.verdict,
        "severity": f.resolution.severity,
        "severity_reason": f.resolution.severity_reason,
        "status": "open",
        "notes": f.resolution.notes,
    })
}

#[cfg(test)]
mod legacy_id_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::current_project::CurrentProject;
    use crate::librarian::tools::TestToolContextBuilder;
    use crate::librarian::workspace::Root;
    use std::sync::Arc;
    use tempfile::TempDir;

    /// A context reading `root`'s derived index: `root` becomes a git checkout that has opted in
    /// (`opt_in_in_place` commits its `.gitignore` alone; the audit reads the working tree).
    fn mk_smoke_ctx(root: std::path::PathBuf) -> ToolContext {
        crate::librarian::tools::testfixture::opt_in_in_place(&root);
        TestToolContextBuilder::new()
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(Arc::new(CurrentProject {
                abs_path: root.clone(),
                git_root: root,
                main_root: None,
                umbrella: None,
            }))
            .build()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn lsp_wiring_resolves_real_symbol_end_to_end() {
        use crate::lsp::{MockLspClient, MockLspProvider};
        use crate::symbol_model::{SymbolInfo, SymbolKind};

        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("foo.py"), "def bar():\n    pass\n").unwrap();
        std::fs::create_dir_all(tmp.path().join("docs")).unwrap();
        std::fs::write(tmp.path().join("docs/spec.md"), "See `foo.py:bar`.\n").unwrap();

        let mock_client = MockLspClient::new().with_symbols(
            tmp.path().join("foo.py"),
            vec![SymbolInfo {
                name: "bar".to_string(),
                name_path: "bar".to_string(),
                kind: SymbolKind::Function,
                file: tmp.path().join("foo.py"),
                start_line: 0,
                end_line: 1,
                range_start_line: None,
                start_col: 0,
                children: vec![],
                detail: None,
            }],
        );

        let mut ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        ctx.lsp = MockLspProvider::with_client(mock_client);

        let result = call(
            &ctx,
            serde_json::json!({
                "emit_tracker": false,
                "paths": ["docs/**/*.md"],
            }),
        )
        .await
        .unwrap();

        assert_eq!(
            result["n_refs_broken"], 0,
            "a real symbol served by the LSP should resolve, not be flagged broken: {result}"
        );
        assert_eq!(
            result["n_refs_unknown"], 0,
            "the real LSP should have been consulted, not skipped as absent: {result}"
        );
        assert_eq!(
            result["scan_meta"]["degraded"], false,
            "a responsive LSP must not be reported as degraded: {result}"
        );
    }

    fn mk_finding(verdict: Verdict, severity: Severity) -> Finding {
        Finding {
            candidate: RefCandidate {
                md_file: "docs/spec.md".to_string(),
                md_line: 1,
                raw_ref: "src/gone.py".to_string(),
                ref_kind: RefKind::FilePath,
                position: RefPosition::InlineSpan,
            },
            resolution: Resolution {
                verdict,
                severity,
                severity_reason: SeverityReason::PolicyDefault,
                notes: None,
            },
        }
    }

    /// `n_refs_found` must equal the three buckets' sum.
    ///
    /// It did not. The counters were three independent filters covering 7 of the 10 `Verdict`
    /// variants, so `ResolvedBasename`, `AmbiguousBasename` and `External` were counted in
    /// `found` and in no bucket — 2,426 of 47,094 refs on this repo, invisible in the summary.
    /// `bucket`'s exhaustive match is the structural guard; this pins the arithmetic that guard
    /// is supposed to produce.
    #[test]
    fn summary_counters_partition_every_verdict() {
        let all = [
            Verdict::Resolved,
            Verdict::ResolvedBasename,
            Verdict::External,
            Verdict::Missing,
            Verdict::FileMissing,
            Verdict::SymbolMissing,
            Verdict::LineOob,
            Verdict::AnchorMissing,
            Verdict::AmbiguousBasename,
            Verdict::LegacyId,
            Verdict::Unknown,
        ];
        let findings: Vec<Finding> = all.iter().map(|v| mk_finding(*v, Severity::Low)).collect();
        let r = build_response(&findings, &[], &Degradation::default(), 1, "never").unwrap();

        let found = r["n_refs_found"].as_u64().unwrap();
        let sum = r["n_refs_resolved"].as_u64().unwrap()
            + r["n_refs_broken"].as_u64().unwrap()
            + r["n_refs_unknown"].as_u64().unwrap();
        assert_eq!(found, all.len() as u64, "one finding per verdict was built");
        assert_eq!(
            sum, found,
            "the three counters must partition n_refs_found; resolved={} broken={} unknown={} \
             sum={sum} found={found}",
            r["n_refs_resolved"], r["n_refs_broken"], r["n_refs_unknown"]
        );
    }

    /// A basename resolution is a SUCCESS, and all three consumers of that judgement must agree.
    /// Before this, `ResolvedBasename` was counted in no bucket, ranked with the *unresolved*
    /// half, and counted toward the fail-on threshold — so `--fail-on low` exited 1 on a working
    /// reference that `docs/RELEASE.md` step 5 calls OK.
    #[test]
    fn resolved_basename_counts_as_resolved_everywhere() {
        let f = [mk_finding(Verdict::ResolvedBasename, Severity::Low)];
        let r = build_response(&f, &[], &Degradation::default(), 1, "low").unwrap();
        assert_eq!(
            r["exit_code"], 0,
            "a successful basename resolution must not trip --fail-on low"
        );
        assert_eq!(r["n_refs_resolved"], 1, "and it must count as resolved");
        assert_eq!(r["n_refs_broken"], 0);
        assert_eq!(r["n_refs_unknown"], 0);
    }

    /// The other side of that condition, so widening the exemption cannot quietly relax the gate.
    /// `AmbiguousBasename` is NOT a success — the basename matched more than one file, and the
    /// author fixes it by adding a path prefix — so it stays in `broken` and stays gating.
    #[test]
    fn ambiguous_basename_still_counts_against_the_gate() {
        let f = [mk_finding(Verdict::AmbiguousBasename, Severity::Med)];
        let r = build_response(&f, &[], &Degradation::default(), 1, "med").unwrap();
        assert_eq!(
            r["exit_code"], 1,
            "an ambiguous basename must still trip --fail-on med"
        );
        assert_eq!(r["n_refs_broken"], 1, "and it belongs in the broken bucket");
        assert_eq!(r["n_refs_resolved"], 0);
    }

    /// The CLI's `--fail-on` value set and the set `build_response` honors are
    /// the same list, so they cannot drift. They did drift once, for two months.
    #[test]
    fn fail_on_values_are_exactly_what_build_response_honors() {
        // Every listed value must be accepted. Kills "someone adds a value to
        // FAIL_ON_VALUES that the engine has no arm for".
        for v in FAIL_ON_VALUES {
            let r = build_response(
                &[mk_finding(Verdict::Missing, Severity::High)],
                &[],
                &Degradation::default(),
                1,
                v,
            );
            assert!(
                r.is_ok(),
                "FAIL_ON_VALUES lists `{v}` but build_response rejects it"
            );
        }

        // The other direction. Without this the loop above stays green when a
        // value is DELETED from the list — which is exactly how `med` and `low`
        // stayed unreachable from the CLI after the engine learned them.
        for required in ["high", "med", "low", "never"] {
            assert!(
                FAIL_ON_VALUES.contains(&required),
                "`{required}` is documented in the librarian input schema and honored \
                 by build_response, so the CLI must accept it"
            );
        }

        // An unlisted value must be REJECTED, not silently treated as `never` —
        // the original defect was a gate that reported success while gating
        // nothing.
        assert!(
            build_response(&[], &[], &Degradation::default(), 0, "medium").is_err(),
            "an unknown fail_on value must error rather than behave like `never`"
        );
    }

    /// `build_response` shows only the first 50 findings but computes `exit_code` over
    /// every one of them. Ranking by `(unresolved, severity)` before truncating is what
    /// keeps those two consumers agreeing: a `--fail-on high` run that exits 1 must SHOW
    /// the finding that drove it. Pre-fix, `findings.iter().take(50)` took scan order, so
    /// the gate could report failure with 50 `resolved` refs as its entire output.
    ///
    /// This fixture pins the **unresolved** half of the key. Every finding carries
    /// `Severity::High`, so a ranking that sorted on severity alone would be a stable
    /// no-op and strand the one broken ref at index 50 — outside the window.
    ///
    /// Regression guard for
    /// `docs/issues/archive/2026-08-06-audit-doc-refs-gate-hides-its-own-cause.md`.
    #[test]
    fn ranking_surfaces_the_unresolved_finding_hidden_behind_a_full_window() {
        let mut findings: Vec<Finding> = (0..50)
            .map(|_| mk_finding(Verdict::Resolved, Severity::High))
            .collect();
        findings.push(mk_finding(Verdict::Missing, Severity::High));

        let r = build_response(&findings, &[], &Degradation::default(), 1, "high")
            .expect("`high` is a valid fail_on value");

        assert_eq!(
            r["exit_code"], 1,
            "one Missing/High finding must fail a --fail-on high run"
        );

        let shown = r["findings"].as_array().expect("findings is an array");
        assert_eq!(
            shown.len(),
            50,
            "the cap still applies — ranking is presentation only"
        );
        assert_eq!(
            shown[0]["verdict"], "missing",
            "the finding that DROVE exit_code=1 must lead the window, else the gate \
             reports failure and hides its own cause; first shown verdict was {}",
            shown[0]["verdict"]
        );
    }

    /// The **severity** half of the same key. Every finding here is unresolved, so a
    /// ranking that sorted on the resolved/unresolved dimension alone would be a stable
    /// no-op and strand the single `High` at index 50 — the gate would again exit 1 while
    /// showing nothing but `Low`s.
    ///
    /// Paired with `ranking_surfaces_the_unresolved_finding_hidden_behind_a_full_window`:
    /// each fixture holds one dimension uniform so that dropping the *other* dimension
    /// from the sort key is observable. Neither test alone pins both.
    #[test]
    fn ranking_surfaces_the_high_severity_finding_among_low_severity_breakage() {
        let mut findings: Vec<Finding> = (0..50)
            .map(|_| mk_finding(Verdict::Missing, Severity::Low))
            .collect();
        findings.push(mk_finding(Verdict::Missing, Severity::High));

        let r = build_response(&findings, &[], &Degradation::default(), 1, "high")
            .expect("`high` is a valid fail_on value");

        assert_eq!(
            r["exit_code"], 1,
            "one Missing/High finding must fail a --fail-on high run"
        );

        let shown = r["findings"].as_array().expect("findings is an array");
        assert_eq!(
            shown.len(),
            50,
            "the cap still applies — ranking is presentation only"
        );
        assert_eq!(
            shown[0]["severity"], "high",
            "the high-severity finding that drove exit_code=1 must lead the window; \
             first shown severity was {}",
            shown[0]["severity"]
        );
    }

    #[test]
    fn fail_on_never_is_always_zero() {
        let findings = vec![mk_finding(Verdict::Missing, Severity::High)];
        let result = build_response(&findings, &[], &Degradation::default(), 1, "never").unwrap();
        assert_eq!(result["exit_code"], 0);
    }

    #[test]
    fn fail_on_high_ignores_med_severity() {
        let findings = vec![mk_finding(Verdict::Missing, Severity::Med)];
        let result = build_response(&findings, &[], &Degradation::default(), 1, "high").unwrap();
        assert_eq!(
            result["exit_code"], 0,
            "a Med finding should not trip fail_on=high"
        );
    }

    /// A baseline lowers the exit code only for the findings it holds: a held `high` finding
    /// no longer trips `--fail-on high`, a different one still does, and the line number of a
    /// `file:line` reference is not part of the key.
    #[test]
    fn baseline_holds_known_findings_and_trips_on_a_new_one() {
        let known = mk_finding(Verdict::Missing, Severity::High);
        let mut fresh = mk_finding(Verdict::Missing, Severity::High);
        fresh.candidate.raw_ref = "src/new-gone.py".to_string();
        let baseline = Baseline::parse(&Baseline::render(&[&known]));

        assert_eq!(
            exit_code_for(std::slice::from_ref(&known), "high", &baseline).unwrap(),
            0
        );
        assert_eq!(
            exit_code_for(&[known.clone(), fresh], "high", &baseline).unwrap(),
            1,
            "a finding the baseline does not hold must still trip the gate"
        );

        let mut moved = known.clone();
        moved.candidate.raw_ref = "src/gone.py:471".to_string();
        assert!(
            baseline.holds(&moved),
            "the line number must not be part of the key"
        );
    }

    /// `--write-baseline` writes what reaches the threshold and nothing below it, and the file
    /// it writes makes the same run exit 0.
    #[test]
    fn written_baseline_makes_the_same_findings_pass() {
        let high = mk_finding(Verdict::Missing, Severity::High);
        let mut low = mk_finding(Verdict::Missing, Severity::Low);
        low.candidate.raw_ref = "src/low-gone.py".to_string();
        let all = [high.clone(), low];
        let at = findings_at_threshold(&all, "high");
        assert_eq!(at.len(), 1, "only the high finding reaches `high`");
        let baseline = Baseline::parse(&Baseline::render(&at));
        assert_eq!(exit_code_for(&all, "high", &baseline).unwrap(), 0);
        assert_eq!(
            exit_code_for(&all, "low", &baseline).unwrap(),
            1,
            "the low finding is not held, so a stricter gate still trips"
        );
    }

    #[test]
    fn fail_on_high_trips_on_high_severity() {
        let findings = vec![mk_finding(Verdict::Missing, Severity::High)];
        let result = build_response(&findings, &[], &Degradation::default(), 1, "high").unwrap();
        assert_eq!(result["exit_code"], 1);
    }

    #[test]
    fn fail_on_med_trips_on_med_and_high_but_not_low() {
        let med = build_response(
            &[mk_finding(Verdict::Missing, Severity::Med)],
            &[],
            &Degradation::default(),
            1,
            "med",
        )
        .unwrap();
        assert_eq!(med["exit_code"], 1, "med finding should trip fail_on=med");

        let high = build_response(
            &[mk_finding(Verdict::Missing, Severity::High)],
            &[],
            &Degradation::default(),
            1,
            "med",
        )
        .unwrap();
        assert_eq!(
            high["exit_code"], 1,
            "high finding should also trip fail_on=med"
        );

        let low = build_response(
            &[mk_finding(Verdict::Missing, Severity::Low)],
            &[],
            &Degradation::default(),
            1,
            "med",
        )
        .unwrap();
        assert_eq!(
            low["exit_code"], 0,
            "low finding should not trip fail_on=med"
        );
    }

    #[test]
    fn fail_on_low_trips_on_any_unresolved_severity() {
        let result = build_response(
            &[mk_finding(Verdict::Unknown, Severity::Low)],
            &[],
            &Degradation::default(),
            1,
            "low",
        )
        .unwrap();
        assert_eq!(
            result["exit_code"], 1,
            "even a Low-severity finding should trip fail_on=low"
        );
    }

    #[test]
    fn fail_on_low_is_silent_when_all_resolved() {
        let result = build_response(
            &[mk_finding(Verdict::Resolved, Severity::Low)],
            &[],
            &Degradation::default(),
            1,
            "low",
        )
        .unwrap();
        assert_eq!(
            result["exit_code"], 0,
            "a Resolved verdict should never trip any fail_on level"
        );
    }

    #[test]
    fn fail_on_any_alias_matches_low_semantics() {
        let result = build_response(
            &[mk_finding(Verdict::Unknown, Severity::Low)],
            &[],
            &Degradation::default(),
            1,
            "any",
        )
        .unwrap();
        assert_eq!(
            result["exit_code"], 1,
            "undocumented `any` alias should keep working like `low`"
        );
    }

    #[test]
    fn fail_on_unknown_value_is_rejected() {
        let err = build_response(&[], &[], &Degradation::default(), 1, "critical").unwrap_err();
        assert!(
            format!("{err}").contains("critical"),
            "error should name the bad value; got: {err}"
        );
    }

    /// The scan may report incomplete coverage; it may not report a live server as down.
    ///
    /// `lsp_behind_index` fires only on a branch where the server ANSWERED, and the old
    /// key name — `lsp_languages_offline` — asserted the opposite. That is not a
    /// cosmetic complaint: on 2026-08-16 a tracker-hygiene sweep read
    /// `lsp_languages_offline: ["rust"]`, concluded rust-analyzer was down, and threw
    /// away a scan whose numbers were fine.
    ///
    /// See `docs/issues/archive/2026-08-16-audit-doc-refs-calls-a-warming-lsp-offline.md`.
    #[test]
    fn scan_meta_reports_degradation_without_calling_a_live_server_offline() {
        let degradation = Degradation {
            languages: vec!["rust".to_string()],
            causes: [("rust".to_string(), vec!["lsp_behind_index".to_string()])]
                .into_iter()
                .collect(),
            ..Default::default()
        };
        let r = build_response(&[], &[], &degradation, 1, "never").unwrap();
        let meta = &r["scan_meta"];

        // `degraded` stays true — coverage really was incomplete, and the 2026-08-06 fix
        // that made it so is deliberately preserved.
        assert_eq!(meta["degraded"], true, "coverage was incomplete: {meta}");
        assert_eq!(meta["lsp_languages_degraded"][0], "rust");

        // The cause is what makes the flag actionable: a caller reading `lsp_behind_index`
        // knows the server is up and re-running will resolve it.
        assert_eq!(meta["degraded_causes"]["rust"][0], "lsp_behind_index");

        assert!(
            meta.get("lsp_languages_offline").is_none(),
            "the key that made the false claim must be gone, not merely joined: {meta}"
        );
        assert!(
            !meta.to_string().contains("offline"),
            "no part of scan_meta may call a server that answered offline: {meta}"
        );
    }

    #[tokio::test]
    async fn smoke_scan_yields_zero_on_clean_repo() {
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("foo.py"), "x = 1\n").unwrap();
        std::fs::create_dir_all(tmp.path().join("docs")).unwrap();
        std::fs::write(tmp.path().join("docs/spec.md"), "See `foo.py`.\n").unwrap();

        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let result = call(
            &ctx,
            serde_json::json!({
                "emit_tracker": false,
                "paths": ["docs/**/*.md"],
            }),
        )
        .await
        .unwrap();

        assert_eq!(result["n_refs_broken"], 0);
        assert_eq!(result["exit_code"], 0);
    }

    #[tokio::test]
    async fn scope_repo_is_rejected() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("docs")).unwrap();
        std::fs::write(tmp.path().join("docs/spec.md"), "hello\n").unwrap();
        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let err = call(
            &ctx,
            serde_json::json!({"emit_tracker": false, "scope": "repo"}),
        )
        .await
        .unwrap_err();
        assert!(
            format!("{err}").contains("project-scoped"),
            "error should explain audit_doc_refs is project-scoped; got: {err}"
        );
    }

    #[tokio::test]
    async fn scope_umbrella_is_rejected() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("docs")).unwrap();
        std::fs::write(tmp.path().join("docs/spec.md"), "hello\n").unwrap();
        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let err = call(
            &ctx,
            serde_json::json!({"emit_tracker": false, "scope": "umbrella"}),
        )
        .await
        .unwrap_err();
        assert!(
            format!("{err}").contains("project-scoped"),
            "error should explain audit_doc_refs is project-scoped; got: {err}"
        );
    }

    #[tokio::test]
    async fn scope_project_is_accepted() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("docs")).unwrap();
        std::fs::write(tmp.path().join("docs/spec.md"), "hello\n").unwrap();
        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let result = call(
            &ctx,
            serde_json::json!({"emit_tracker": false, "scope": "project"}),
        )
        .await
        .unwrap();
        assert_eq!(result["exit_code"], 0);
    }

    #[tokio::test]
    async fn scope_absent_is_accepted() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("docs")).unwrap();
        std::fs::write(tmp.path().join("docs/spec.md"), "hello\n").unwrap();
        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let result = call(&ctx, serde_json::json!({"emit_tracker": false}))
            .await
            .unwrap();
        assert_eq!(result["exit_code"], 0);
    }

    /// A default call (no `emit_tracker`) is a read: the adapter takes no write lock for it and
    /// the answer carries no `tracker_error`, because no tracker is attempted.
    // mutation: let `is_write` treat the default audit as a write.
    #[tokio::test]
    async fn a_default_audit_takes_no_write_lock_and_attempts_no_tracker() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[
            ("foo.py", "x = 1\n"),
            ("docs/spec.md", "See `foo.py`.\n"),
        ]);
        let ctx = crate::librarian::tools::testfixture::derived_ctx(
            crate::librarian::tools::testfixture::plain(&root),
        );
        let input = serde_json::json!({"action": "audit_doc_refs"});
        assert!(
            !crate::librarian::adapter::librarian_call_is_write("librarian", &input),
            "a default audit takes the write lock"
        );

        let result = call(&ctx, serde_json::json!({"paths": ["docs/**/*.md"]}))
            .await
            .unwrap();

        assert!(result.get("tracker_error").is_none(), "{result}");
        assert!(!root.join("docs/trackers").exists());
    }

    /// `emit_tracker` and `tracker_id` are no parameters: through the `librarian` dispatcher a call
    /// that passes them is a read, attempts no tracker (no `tracker_error`, no file), and its
    /// `ignored_params` names both keys.
    // mutation: let `is_write` treat `emit_tracker: true` as a write.
    #[tokio::test]
    async fn emit_tracker_and_tracker_id_are_ignored_and_no_tracker_is_attempted() {
        use crate::librarian::tools::Tool as _;
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[
            ("foo.py", "x = 1\n"),
            ("docs/spec.md", "See `foo.py`.\n"),
        ]);
        let ctx = crate::librarian::tools::testfixture::derived_ctx(
            crate::librarian::tools::testfixture::plain(&root),
        );
        let input = serde_json::json!({
            "action": "audit_doc_refs",
            "emit_tracker": true,
            "tracker_id": "doc-ref-audit",
            "paths": ["docs/**/*.md"],
        });
        assert!(
            !crate::librarian::adapter::librarian_call_is_write("librarian", &input),
            "emit_tracker makes no write"
        );

        let result = crate::librarian::tools::librarian::Librarian
            .call(&ctx, input)
            .await
            .unwrap();

        assert!(result.get("tracker_error").is_none(), "{result}");
        assert_eq!(
            result["ignored_params"]["keys"],
            serde_json::json!(["emit_tracker", "tracker_id"]),
            "{result}"
        );
        assert_eq!(result.get("tracker_id"), Some(&Value::Null), "{result}");
        assert_eq!(result.get("tracker_path"), Some(&Value::Null), "{result}");
        assert!(!root.join("docs/trackers").exists());
    }

    /// A guard that removes a file the test must not leave behind if the code under test writes it
    /// outside the project (the failure it looks for).
    struct RemoveOnDrop(std::path::PathBuf);
    impl Drop for RemoveOnDrop {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn baseline_args(path: &str) -> Value {
        serde_json::json!({
            "paths": ["docs/**/*.md"],
            "baseline": path,
            "write_baseline": true,
            "fail_on": "any",
        })
    }

    fn audit_project() -> (
        tempfile::TempDir,
        std::path::PathBuf,
        crate::librarian::tools::ToolContext,
    ) {
        let (tmp, root) = crate::librarian::derived::testkit::opted_in(&[
            ("foo.py", "x = 1\n"),
            ("docs/spec.md", "See `gone.py`.\n"),
        ]);
        let ctx = crate::librarian::tools::testfixture::derived_ctx(
            crate::librarian::tools::testfixture::plain(&root),
        );
        (tmp, root, ctx)
    }

    /// `--write-baseline` writes the baseline inside the project, and the next run reads it back.
    /// This is the path the write door must keep open.
    // mutation: refuse every baseline write.
    #[tokio::test]
    async fn a_baseline_is_written_inside_the_project_and_read_back() {
        let (_tmp, root, ctx) = audit_project();

        let written = call(&ctx, baseline_args("docs/base.txt")).await.unwrap();

        assert_eq!(written["exit_code"], 0, "{written}");
        assert_eq!(written["baseline_written"]["path"], "docs/base.txt");
        let text = std::fs::read_to_string(root.join("docs/base.txt")).unwrap();
        assert!(text.contains("gone.py"), "the finding is held: {text}");

        let mut again = baseline_args("docs/base.txt");
        again["write_baseline"] = Value::Bool(false);
        let read = call(&ctx, again).await.unwrap();
        assert_eq!(read["exit_code"], 0, "{read}");
        assert!(read["baselined"].as_u64().unwrap() >= 1, "{read}");
    }

    /// A baseline path spelled with `..` is refused, and nothing is written outside the project.
    // mutation: write with `std::fs::write` and no door.
    #[tokio::test]
    async fn a_baseline_path_that_leaves_the_project_is_refused() {
        let (_tmp, root, ctx) = audit_project();
        let name = format!(
            "codescout-baseline-escape-{}-{}.txt",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let outside = root.parent().unwrap().join(&name);
        let _cleanup = RemoveOnDrop(outside.clone());

        let result = call(&ctx, baseline_args(&format!("../{name}"))).await;

        assert!(result.is_err(), "a path outside the project is refused");
        assert!(!outside.exists(), "nothing is written outside the project");
    }

    /// A baseline path that runs through a directory link out of the project is refused.
    // mutation: write with `std::fs::write` and no door.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_baseline_path_behind_a_link_out_of_the_project_is_refused() {
        let (_tmp, root, ctx) = audit_project();
        let elsewhere = tempfile::TempDir::new().unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), root.join("out")).unwrap();

        let result = call(&ctx, baseline_args("out/base.txt")).await;

        assert!(result.is_err(), "a path behind a link out is refused");
        assert!(
            !elsewhere.path().join("base.txt").exists(),
            "nothing is written through the link"
        );
    }

    /// A baseline path that is itself a link is refused, and the file it points at is untouched.
    // mutation: write with `std::fs::write` and no door.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_baseline_that_is_a_link_is_refused_and_its_target_is_kept() {
        let (_tmp, root, ctx) = audit_project();
        std::fs::write(root.join("target.txt"), "keep\n").unwrap();
        std::os::unix::fs::symlink(root.join("target.txt"), root.join("base.txt")).unwrap();

        let result = call(&ctx, baseline_args("base.txt")).await;

        assert!(result.is_err(), "a link is not written through");
        assert_eq!(
            std::fs::read_to_string(root.join("target.txt")).unwrap(),
            "keep\n"
        );
    }

    /// A call that writes a baseline is a write for the guards: the project write lock and the
    /// refusal when file writes are off. A call without the flag stays a read.
    // mutation: leave `audit_doc_refs` in the unconditional reads of `librarian_call_is_write`.
    #[test]
    fn writing_a_baseline_is_a_write_and_the_audit_without_it_is_a_read() {
        use crate::librarian::adapter::librarian_call_is_write as is_write;
        let with = |extra: Value| {
            let mut input = serde_json::json!({"action": "audit_doc_refs", "baseline": "b.txt"});
            input
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            input
        };
        assert!(is_write(
            "librarian",
            &with(serde_json::json!({"write_baseline": true}))
        ));
        assert!(!is_write(
            "librarian",
            &with(serde_json::json!({"write_baseline": false}))
        ));
        assert!(!is_write("librarian", &with(serde_json::json!({}))));
        assert!(!is_write(
            "librarian",
            &serde_json::json!({"action": "audit_doc_refs"})
        ));
    }

    #[tokio::test]
    async fn outputguard_caps_findings_inline() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("docs")).unwrap();
        let mut body = String::new();
        for i in 0..50 {
            body.push_str(&format!("`src/gone{i}.py`\n"));
        }
        let spec = tmp.path().join("docs/spec.md");
        std::fs::write(&spec, format!("{body}`src/gone50.py`\n")).unwrap();

        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let args = serde_json::json!({"paths": ["docs/**/*.md"]});
        let result = call(&ctx, args.clone()).await.unwrap();

        assert_eq!(
            result["findings"].as_array().unwrap().len(),
            50,
            "findings should be capped at 50"
        );
        assert_eq!(result["overflow"]["total"], 51);
        assert_eq!(result["overflow"]["by_file"]["docs/spec.md"], 51);
        let hint = result["overflow"]["hint"].as_str().unwrap();
        assert!(hint.contains(r#"read_file(path="docs/spec.md")"#), "{hint}");
        assert!(!hint.contains("tracker"), "{hint}");

        // Move the 51st finding to a different file and resolve it so it sorts after
        // the missing references regardless of the order in which the files are read.
        std::fs::write(&spec, body).unwrap();
        let other = "docs/extra[1].md";
        std::fs::write(tmp.path().join("known.py"), "x = 1\n").unwrap();
        std::fs::write(tmp.path().join(other), "`known.py`\n").unwrap();
        std::fs::write(tmp.path().join("docs/extra1.md"), "No references.\n").unwrap();
        let result = call(&ctx, args).await.unwrap();
        assert_eq!(result["overflow"]["total"], 51);
        assert_eq!(result["overflow"]["by_file"][other], 1);

        let hint = result["overflow"]["hint"].as_str().unwrap();
        assert!(!hint.contains("tracker"), "{hint}");
        let (_, paths) = hint
            .rsplit_once("paths=")
            .expect("a reusable paths argument");
        let paths: Vec<String> = serde_json::from_str(paths).unwrap();
        let focused = call(&ctx, serde_json::json!({"paths": paths}))
            .await
            .unwrap();
        assert_eq!(focused["n_files_scanned"], 1, "{focused}");
        assert_eq!(focused["findings"][0]["md_file"], other, "{focused}");
    }

    #[test]
    fn glob_explosion_returns_recoverable() {
        // A glob that matches more files than the cap must be a RECOVERABLE error —
        // the caller can tighten the glob and retry — not a hard failure.
        //
        // Tested through the pure `enforce_file_cap` seam. It used to set
        // LIBRARIAN_AUDIT_MAX_FILES=1 with `set_var` (and needed `#[serial]` for it),
        // which is UB in a parallel test binary. See the note in config/global.rs.
        let err = enforce_file_cap(5, 1).unwrap_err();
        assert!(
            err.downcast_ref::<LibrarianRecoverableError>().is_some(),
            "a glob explosion must be recoverable, not a hard failure; got: {err}"
        );
        let msg = format!("{err}");
        assert!(
            msg.contains("cap") && msg.contains('5'),
            "error should name the cap and the actual count; got: {msg}"
        );
    }

    #[test]
    fn within_the_cap_is_ok() {
        assert!(enforce_file_cap(1, 5).is_ok());
        assert!(enforce_file_cap(5, 5).is_ok(), "the cap itself is allowed");
    }
    #[test]
    fn basename_index_flags_truncation_only_when_a_file_was_left_out() {
        let tmp = TempDir::new().unwrap();
        for n in ["a.txt", "b.txt", "c.txt"] {
            std::fs::write(tmp.path().join(n), "x").unwrap();
        }
        // Cap below the file count: a file was left out.
        let (index, truncated) = build_basename_index(tmp.path(), 2);
        assert!(truncated, "3 files with cap 2 must report truncation");
        assert_eq!(index.len(), 2, "exactly cap files are indexed");
        // Cap equal to the file count: nothing was left out, even though the walk
        // hit the cap exactly.
        let (index, truncated) = build_basename_index(tmp.path(), 3);
        assert!(!truncated, "3 files with cap 3 is a complete index");
        assert_eq!(index.len(), 3);
        // Cap above the file count.
        let (_, truncated) = build_basename_index(tmp.path(), 100);
        assert!(!truncated);
    }

    #[test]
    fn basename_index_trailing_directories_do_not_count_as_truncation() {
        // The walk may yield directory entries after the cap is reached; only a
        // FILE left out makes the index incomplete.
        // Directories named to sort AFTER the file: with the walk sorted, the entries following
        // the cap-th file are exactly these, so a cap check placed before the `is_file` filter
        // would trip on the first one and report a truncation that never happened.
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("only.txt"), "x").unwrap();
        for d in ["z1", "z2", "z3"] {
            std::fs::create_dir_all(tmp.path().join(d)).unwrap();
        }
        let (_, truncated) = build_basename_index(tmp.path(), 1);
        assert!(!truncated);
    }

    #[tokio::test]
    async fn existing_file_beyond_index_cap_is_not_reported_missing() {
        // Bug: a bare-basename ref to a file in the un-indexed tail of a capped
        // walk was reported as `Missing` (High) — a claim of absence about a file
        // that exists. The cap is injected through `call_with_index_cap`, so no
        // 50,000-file fixture and no `set_var` is needed.
        let tmp = TempDir::new().unwrap();
        for (dir, name) in [("x", "a.py"), ("y", "b.py"), ("z", "c.py")] {
            std::fs::create_dir_all(tmp.path().join(dir)).unwrap();
            std::fs::write(tmp.path().join(dir).join(name), "x = 1\n").unwrap();
        }
        std::fs::create_dir_all(tmp.path().join("docs")).unwrap();
        std::fs::write(
            tmp.path().join("docs/spec.md"),
            "See `a.py`, `b.py` and `c.py`.\n",
        )
        .unwrap();

        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let args = serde_json::json!({"emit_tracker": false, "paths": ["docs/**/*.md"]});

        // Control: an uncapped index resolves all three by basename and says so.
        let full = call_with_index_cap(&ctx, args.clone(), MAX_INDEXED_FILES_DEFAULT)
            .await
            .unwrap();
        assert_eq!(full["n_refs_broken"], 0, "{full}");
        assert_eq!(
            full["scan_meta"]["basename_index_truncated"], false,
            "{full}"
        );

        // Cap of 1: at most one of the four files is indexed.
        let capped = call_with_index_cap(&ctx, args, 1).await.unwrap();

        assert_eq!(
            capped["n_refs_broken"], 0,
            "an existing file must never become a Missing finding: {capped}"
        );
        assert!(
            capped["n_refs_unknown"].as_u64().unwrap() >= 2,
            "un-indexed refs are Unknown, not Missing: {capped}"
        );
        assert_eq!(
            capped["scan_meta"]["basename_index_truncated"], true,
            "the truncation must be named in the output: {capped}"
        );
        assert!(
            capped["findings"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f["verdict"] != "missing"),
            "{capped}"
        );
    }

    #[tokio::test]
    async fn genuinely_absent_ref_stays_missing_when_index_is_complete() {
        // Silence on a trustworthy negative: a complete index keeps `Missing`.
        // A BARE basename, so the lookup really goes through the index. Its severity
        // is capped (inferred path), but the verdict, which `n_refs_broken` counts, is
        // still `missing`.
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("docs")).unwrap();
        std::fs::write(tmp.path().join("docs/spec.md"), "See `gone.py`.\n").unwrap();
        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let r = call_with_index_cap(
            &ctx,
            serde_json::json!({"emit_tracker": false, "paths": ["docs/**/*.md"]}),
            MAX_INDEXED_FILES_DEFAULT,
        )
        .await
        .unwrap();
        assert_eq!(r["n_refs_broken"], 1, "{r}");
        assert_eq!(r["scan_meta"]["basename_index_truncated"], false, "{r}");
    }
    #[tokio::test]
    async fn truncated_link_ref_is_unknown_med_and_gates_at_med_but_not_high() {
        // The link kind was the only `missing`/`high` kind on this path (path/line/symbol refs
        // were already capped to `low` as inferred paths), so it is the one the truncation must
        // not let slip under `--fail-on med`. Sorted walk + cap 1: only `docs/spec.md` (the
        // first file) is indexed, so `b.md` falls in the un-indexed tail.
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("docs")).unwrap();
        std::fs::create_dir_all(tmp.path().join("y")).unwrap();
        std::fs::write(tmp.path().join("y/b.md"), "# b\n").unwrap();
        std::fs::write(tmp.path().join("docs/spec.md"), "See [b](b.md).\n").unwrap();
        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let args = |fail_on: &str| serde_json::json!({"emit_tracker": false, "paths": ["docs/**/*.md"], "fail_on": fail_on});

        let med = call_with_index_cap(&ctx, args("med"), 1).await.unwrap();
        let finding = &med["findings"][0];
        assert_eq!(finding["ref_kind"], "link", "{med}");
        assert_eq!(finding["verdict"], "unknown", "{med}");
        assert_eq!(finding["severity"], "med", "{med}");
        assert_eq!(med["n_refs_broken"], 0, "{med}");
        assert_eq!(
            med["exit_code"], 1,
            "a truncated link must still trip fail_on=med: {med}"
        );

        let high = call_with_index_cap(&ctx, args("high"), 1).await.unwrap();
        assert_eq!(
            high["exit_code"], 0,
            "unproven absence must not gate at high: {high}"
        );

        // Control: the same ref against a complete index resolves by basename.
        let full = call_with_index_cap(&ctx, args("med"), MAX_INDEXED_FILES_DEFAULT)
            .await
            .unwrap();
        assert_eq!(
            full["findings"][0]["verdict"], "resolved_basename",
            "{full}"
        );
        assert_eq!(full["exit_code"], 0, "{full}");
    }

    #[tokio::test]
    async fn genuinely_absent_link_stays_missing_high_when_index_is_complete() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("docs")).unwrap();
        std::fs::write(tmp.path().join("docs/spec.md"), "See [g](gone.md).\n").unwrap();
        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let r = call_with_index_cap(
            &ctx,
            serde_json::json!({"emit_tracker": false, "paths": ["docs/**/*.md"], "fail_on": "high"}),
            MAX_INDEXED_FILES_DEFAULT,
        )
        .await
        .unwrap();
        let finding = &r["findings"][0];
        assert_eq!(finding["verdict"], "missing", "{r}");
        assert_eq!(finding["severity"], "high", "{r}");
        assert_eq!(r["exit_code"], 1, "{r}");
    }

    #[tokio::test]
    async fn single_indexed_copy_on_truncated_index_does_not_give_a_false_line_oob() {
        // `a/x.py` (3 lines) is the one indexed file under a sorted walk with cap 1; `b/x.py`
        // (100 lines) is in the un-indexed tail and is what the doc cites. Before the fix the
        // audit range-checked `a/x.py` and reported `line_oob`/med.
        let tmp = TempDir::new().unwrap();
        for d in ["a", "b", "docs"] {
            std::fs::create_dir_all(tmp.path().join(d)).unwrap();
        }
        std::fs::write(tmp.path().join("a/x.py"), "1\n2\n3\n").unwrap();
        std::fs::write(tmp.path().join("b/x.py"), "l\n".repeat(100)).unwrap();
        std::fs::write(tmp.path().join("docs/spec.md"), "See `x.py:50`.\n").unwrap();
        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let args = serde_json::json!({"emit_tracker": false, "paths": ["docs/**/*.md"]});

        let capped = call_with_index_cap(&ctx, args.clone(), 1).await.unwrap();
        let f = &capped["findings"][0];
        assert_eq!(f["verdict"], "unknown", "{capped}");
        assert_eq!(f["severity_reason"], "basename_index_truncated", "{capped}");
        assert_eq!(capped["n_refs_broken"], 0, "{capped}");

        // Control: against a complete index the same ref is the honest ambiguity.
        let full = call_with_index_cap(&ctx, args, MAX_INDEXED_FILES_DEFAULT)
            .await
            .unwrap();
        assert_eq!(
            full["findings"][0]["verdict"], "ambiguous_basename",
            "{full}"
        );
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn default_scan_excludes_docs_agents() {
        // H-6 (C): docs/agents/** lives in DEFAULT_AUDIT_EXCLUDES because the
        // files there describe reader-side paths (in the reader's repo) and
        // produce only FPs against the audited project. The default scan
        // must skip them.
        let tmp = TempDir::new().unwrap();
        let agents = tmp.path().join("docs/agents");
        std::fs::create_dir_all(&agents).unwrap();
        std::fs::write(agents.join("copilot.md"), "# Copilot\n").unwrap();
        let other = tmp.path().join("docs/other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("guide.md"), "# Guide\n").unwrap();

        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let result = call(&ctx, serde_json::json!({"emit_tracker": false}))
            .await
            .unwrap();
        let n_scanned = result["n_files_scanned"].as_u64().unwrap();
        assert_eq!(
            n_scanned, 1,
            "default scan should exclude docs/agents/** — only docs/other/guide.md should be scanned"
        );
    }
    #[tokio::test]
    #[serial_test::serial]
    async fn default_scan_excludes_raw_eval_run_transcripts() {
        // A captured model review under docs/evals/data/<eval>/runs/ is data, not
        // documentation: its links point into the worktree it ran in, deleted after the
        // run. The fixture's README sits in the SAME eval dir, so a glob that swallowed
        // the whole data dir (dropping README coverage) fails this test just as a
        // missing exclude does. Its body is inert: n_files_scanned is the assertion.
        let tmp = TempDir::new().unwrap();
        let eval = tmp.path().join("docs/evals/data/2026-01-01-x");
        std::fs::create_dir_all(eval.join("runs")).unwrap();
        std::fs::write(
            eval.join("runs/a.review.md"),
            "[`f.rs:1`](/gone/worktree/f.rs:1)\n",
        )
        .unwrap();
        std::fs::write(eval.join("README.md"), "# Eval\n").unwrap();

        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let result = call(&ctx, serde_json::json!({"emit_tracker": false}))
            .await
            .unwrap();
        assert_eq!(
            result["n_files_scanned"].as_u64().unwrap(),
            1,
            "default scan should skip docs/evals/data/*/runs/** and still scan the eval's README.md"
        );
    }

    #[test]
    fn prompt_payload_excludes_survive_a_glob_widening_but_spare_the_readme() {
        // The src/prompts and box-text entries are inert under today's
        // DEFAULT_AUDIT_GLOBS — no include pattern reaches those directories
        // except `**/README.md`, so the payloads are already silent. They
        // exist for the widening that would END that silence, so the widening
        // is what this test simulates: a default-scan assertion would pass
        // just as happily with the entries deleted.
        let tmp = TempDir::new().unwrap();
        let prompts = tmp.path().join("src/prompts");
        std::fs::create_dir_all(prompts.join("guides")).unwrap();
        for payload in [
            "source.md",
            "memory-templates.md",
            "workspace_onboarding_prompt.md",
        ] {
            std::fs::write(prompts.join(payload), "# Payload\n").unwrap();
        }
        std::fs::write(prompts.join("guides/iron-laws-detail.md"), "# Guide\n").unwrap();
        std::fs::write(prompts.join("README.md"), "# Prompts\n").unwrap();
        // The box text files are prompt payloads too: a `docs/**` widening must not reach them.
        let box_text = tmp
            .path()
            .join("docs/boxes/context-engineering/composition/files/k");
        std::fs::create_dir_all(&box_text).unwrap();
        std::fs::write(box_text.join("a.md"), "# Box text\n").unwrap();

        let widened = vec![
            "src/prompts/**/*.md".to_string(),
            "docs/**/*.md".to_string(),
        ];
        let excludes: Vec<String> = DEFAULT_AUDIT_EXCLUDES
            .iter()
            .map(|s| s.to_string())
            .collect();

        let kept: Vec<String> = collect_markdown_files(tmp.path(), &widened, &excludes)
            .unwrap()
            .iter()
            .map(|p| {
                p.strip_prefix(tmp.path())
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(
            kept,
            vec!["src/prompts/README.md"],
            "a widened include set must still drop the payload patterns \
             (the box text files among them), and must still keep the README — \
             its refs are real citations"
        );

        // Discriminator: the same widening without the excludes pulls in all five.
        let unguarded = collect_markdown_files(tmp.path(), &widened, &[]).unwrap();
        assert_eq!(
            unguarded.len(),
            6,
            "sanity: the widened glob really does reach all six files, so the \
             assertion above is measuring the excludes and not the glob"
        );
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn default_scan_covers_changelog_and_contributing() {
        // Both are tracked root-level project docs that are neither CLAUDE.md nor
        // README.md, so neither was ever enumerated — an absence, with no exclusion
        // to notice. The first default run over them found a real broken ref.
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("CHANGELOG.md"), "# Changelog\n").unwrap();
        std::fs::write(tmp.path().join("CONTRIBUTING.md"), "# Contributing\n").unwrap();

        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let result = call(&ctx, serde_json::json!({"emit_tracker": false}))
            .await
            .unwrap();
        assert_eq!(
            result["n_files_scanned"].as_u64().unwrap(),
            2,
            "default scan must cover CHANGELOG.md and CONTRIBUTING.md"
        );
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn changelog_released_sections_drop_below_the_gate_but_unreleased_does_not() {
        // The whole reason CHANGELOG.md could not simply be added to the globs. A
        // shipped release section naming a since-moved path is accurate about the
        // past and unfixable without falsifying it, so it must not gate. The
        // `[Unreleased]` half describes the current tree and must keep gating —
        // this is the single test that keeps the cap from swallowing both.
        let tmp = TempDir::new().unwrap();
        // A real `src/` root, so both refs are judged as *structural* paths.
        // Without it `cap_inferred_path` caps them to med first and the two arms
        // become indistinguishable — the test would pass for the wrong reason.
        std::fs::create_dir_all(tmp.path().join("src")).unwrap();
        std::fs::write(
            tmp.path().join("CHANGELOG.md"),
            "# Changelog\n\n\
                 ## [Unreleased]\n\n\
                 ### Fixed\n\n\
                 - live claim about `src/still_gone.rs`\n\n\
                 ## [1.0.0] — 2026-01-01\n\n\
                 ### Changed\n\n\
                 - shipped change to `src/history_gone.rs`\n",
        )
        .unwrap();

        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let result = call(&ctx, serde_json::json!({"emit_tracker": false}))
            .await
            .unwrap();
        let findings = result["findings"].as_array().unwrap();

        let live = findings
            .iter()
            .find(|f| f["raw_ref"] == "src/still_gone.rs")
            .expect("unreleased ref must still be reported");
        assert_eq!(
            live["severity"], "high",
            "a ref in [Unreleased] must keep gating: {live}"
        );

        let historical = findings
            .iter()
            .find(|f| f["raw_ref"] == "src/history_gone.rs")
            .expect("released ref must still be reported, just below the gate");
        assert_eq!(
            historical["severity"], "med",
            "a ref in a released section must drop below the gate: {historical}"
        );
        assert_eq!(historical["severity_reason"], "released_history");
    }

    /// A report that names its own vocabulary. `severity_reason` tells a reader WHICH
    /// branch capped a finding; it does not tell them whether the finding is their
    /// problem, and the difference between "capped because the path was inferred" and
    /// "capped because the citing file is archived" changes what they do next. Learning
    /// that domain used to mean reading thirteen literals across two producers — which
    /// is how a `med` cap got attributed to `issues_drop` when `inferred_path` was doing
    /// the work, and how a filter written against a guessed `"ok"` printed resolved refs
    /// as problems.
    ///
    /// Derived from the findings actually SHOWN, not from `SeverityReason::ALL`. A legend
    /// listing all thirteen would be documentation the reader has to filter; one listing
    /// the three in front of them is an answer. The absent-reason assertion below is what
    /// pins that distinction.
    #[tokio::test]
    #[serial_test::serial]
    async fn the_report_explains_every_severity_reason_it_actually_used() {
        let tmp = TempDir::new().unwrap();
        // A real `src/` root so both refs read as structural paths — same reason the
        // changelog test above needs it, and without it both collapse to inferred_path
        // and the fixture yields only one reason.
        std::fs::create_dir_all(tmp.path().join("src")).unwrap();
        std::fs::write(
            tmp.path().join("CHANGELOG.md"),
            "# Changelog\n\n\
                 ## [Unreleased]\n\n\
                 - live claim about `src/still_gone.rs`\n\n\
                 ## [1.0.0] — 2026-01-01\n\n\
                 - shipped change to `src/history_gone.rs`\n",
        )
        .unwrap();

        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let result = call(&ctx, serde_json::json!({"emit_tracker": false}))
            .await
            .unwrap();

        let legend = result["severity_legend"]
            .as_object()
            .expect("the report must carry a legend for its own severity_reason values");

        // Every reason present in the shown findings is explained.
        for f in result["findings"].as_array().unwrap() {
            let reason = f["severity_reason"].as_str().unwrap();
            let explanation = legend
                .get(reason)
                .unwrap_or_else(|| panic!("no legend entry for `{reason}`: {legend:?}"));
            assert!(
                explanation.as_str().is_some_and(|s| !s.is_empty()),
                "legend entry for `{reason}` must be a non-empty sentence"
            );
        }

        // This fixture produces both of these, so the legend must carry both.
        assert!(legend.contains_key("policy_default"), "{legend:?}");
        assert!(legend.contains_key("released_history"), "{legend:?}");

        // Discriminating: a legend that simply dumped SeverityReason::ALL would pass
        // every assertion above. Nothing in this fixture is a memory file, so the
        // reader must not be handed an entry for it.
        assert!(
            !legend.contains_key("memory_drop"),
            "the legend must describe the reasons this run used, not the whole enum: {legend:?}"
        );
    }

    #[test]
    fn released_history_boundary_only_applies_to_changelogs() {
        use std::path::Path;
        let text = "# Changelog\n\n## [Unreleased]\n\n- a\n\n## [1.0.0] — 2026-01-01\n";
        // Line 7, 1-based: the first version heading that is not [Unreleased].
        assert_eq!(
            severity::released_history_boundary(text, Path::new("CHANGELOG.md")),
            Some(7)
        );
        // Same text under any other name is not a changelog and gets no boundary —
        // otherwise every doc with a `## [x]` heading would silently stop gating.
        assert_eq!(
            severity::released_history_boundary(text, Path::new("docs/notes.md")),
            None
        );
        // A changelog with nothing released yet has no history to forgive.
        assert_eq!(
            severity::released_history_boundary(
                "# Changelog\n\n## [Unreleased]\n\n- a\n",
                Path::new("CHANGELOG.md")
            ),
            None
        );
    }

    #[test]
    fn released_history_boundary_is_not_fooled_by_a_fenced_example() {
        use std::path::Path;
        // A changelog showing what its own entries look like, inside a fence, in
        // the [Unreleased] section. The only real "## [x]" heading is
        // [Unreleased] itself -- nothing has been released yet, so there is no
        // boundary to find. A line scan with no fence awareness reads the fenced
        // example as a real version heading and returns its line number instead.
        let text = "# Changelog\n\n\
                        ## [Unreleased]\n\n\
                        Example of an entry:\n\n\
                        ```\n\
                        ## [1.2.0] - 2026-01-01\n\
                        ### Fixed\n\
                        - something in src/gone.rs\n\
                        ```\n\n\
                        - a real unreleased change citing src/also-gone.rs\n";
        assert_eq!(
            severity::released_history_boundary(text, Path::new("CHANGELOG.md")),
            None
        );
    }

    #[tokio::test]
    #[serial_test::serial]
    async fn explicit_paths_override_default_exclude() {
        // An explicit `paths` argument bypasses DEFAULT_AUDIT_EXCLUDES so
        // callers can opt back into auditing the excluded subtree on demand
        // (e.g. when a doc-author wants to verify their agent-onboarding
        // docs).
        let tmp = TempDir::new().unwrap();
        let agents = tmp.path().join("docs/agents");
        std::fs::create_dir_all(&agents).unwrap();
        std::fs::write(agents.join("copilot.md"), "# Copilot\n").unwrap();
        let other = tmp.path().join("docs/other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("guide.md"), "# Guide\n").unwrap();

        let ctx = mk_smoke_ctx(tmp.path().to_path_buf());
        let result = call(
            &ctx,
            serde_json::json!({
                "paths": ["docs/**/*.md"],
                "emit_tracker": false
            }),
        )
        .await
        .unwrap();
        let n_scanned = result["n_files_scanned"].as_u64().unwrap();
        assert_eq!(
            n_scanned, 2,
            "explicit paths should override the default exclude — both files scanned"
        );
    }
}
