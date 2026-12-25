//! A full rebuild of the derived index from one commit.
//!
//! [`build_full`] reads a commit through `git2` (never the working tree, and no path from the file
//! system), then rewrites every derived table in one transaction. The inputs are git objects:
//!
//! - the commit's committed blobs: the markdown files, `.codescout/repo.toml`,
//!   `.codescout/librarian.toml` and `.codescout/key-space.toml`;
//! - the augmentation sidecars, committed blobs of the same tree that a document's
//!   `expects_augmentation:` names;
//! - the commit graph: the first-parent history walk (`super::history`) reads earlier commits,
//!   their trees and the blobs it needs.
//!
//! Two clones at one commit therefore give one answer. The working tree is read only by
//! [`update_with_working_tree`](super::worktree::update_with_working_tree).
//!
//! What the tables hold, where the plan left a choice:
//!
//! - `edge`: one row per citation that points at something. `ord` is the citation's position in
//!   its document's citation list, so a bare token dropped as not local (it names nothing) leaves
//!   a gap. `kind` is the resolution (`file`, `entry`, `local`, `unknown_key`, `key_collision`,
//!   `undefined_token`, `ambiguous_token`, `cross_repo`, `malformed`). `target_repo`,
//!   `target_key` and `target_token` are what the citation says as written; a malformed target's
//!   raw text is kept in `target_key`, so a reader must filter on `kind != 'malformed'` before it
//!   treats `target_key` as a key. `dst_key` is the key of the document a `file` or `entry`
//!   citation resolved to (NULL for every other kind). `rel` is the canonical relation of a `File`
//!   or `Entry` citation on a line of a relation paragraph (`**Depends on:** [[b]]` gives
//!   `depends_on`); it is NULL for every other citation, for a bare or malformed citation on such
//!   a line, and for a line inside an event section (from its heading to its last line,
//!   inclusive), which is the event's own text.
//! - `problem`: `invalid_key` (`key` is the key the path gave, when it gave one, and `rel_paths`
//!   the one path) and `duplicate_key` (`rel_paths` every holder, sorted), and the document
//!   problems, each with the document's key (NULL when its path gives none) and the document's
//!   path first in `rel_paths`: `entry_unparsed` (an entry document that does not parse as one),
//!   `augmentation_unparseable` (an `expects_augmentation:` that does not parse), and
//!   `sidecar_missing` and `sidecar_invalid` (a declared sidecar the commit does not hold, or one
//!   that is refused or does not read; the sidecar's path follows the document's). `origin` is
//!   the document's `rel_path` for each of those four and NULL for `invalid_key` and
//!   `duplicate_key`, which the whole key index decides.
//! - `event`: one row per event section (a `###` heading followed by an event comment that reads
//!   back), with its span: `heading_line` to `end_line`, inclusive.
//! - `entry_doc`: one row per entry document (a frontmatter with an `entry_kind` that is present
//!   and not null) that parses as one; one that does not is an `entry_unparsed` problem instead.
//! - `augmentation`: one row per document whose `expects_augmentation:` gives one: the sidecar's
//!   path as read and the shape it holds (NULL columns for a bare `true`).
//! - `skipped`: one row per `(rel_path, reason)`; a repeated pair is stored once.
//! - `checkout`: one row; `rules_source` is always `committed+builtin`, because
//!   `BuildInput::from_commit` is the only way outside `derived` to build an input;
//!   `inputs_digest` is `BuildInput::inputs_digest` of the build, with the parser it ran with.
//! - `doc_history` and `history_meta`: the history walk of the commit, and what it was walked
//!   from (`super::history`).
//! - `worktree_layer`: empty after every build of a commit alone;
//!   [`update_with_working_tree`](super::worktree::update_with_working_tree) writes one row per
//!   working-tree markdown file it laid over `HEAD`.
//!
//! Every stored path but `checkout.root` (the root the caller names) is relative to the
//! repository, with one exception: a sidecar path refused lexically (an absolute path or a `..`
//! segment) is stored in its `sidecar_invalid` problem row as the declaration spelled it, so that
//! row can hold an absolute path written in the committed text.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

use anyhow::Context;
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};

use super::history;
use super::incremental::{self, CacheKey, Parsed};
use super::scan::{blob_text, scan_commit, ScannedFile};
use super::schema::SCHEMA_VERSION;
use super::worktree::LayerRow;
use crate::librarian::augmentation_sidecar::{refuse_lexical_escape, AugmentationSidecar};
use crate::librarian::classify::{
    classify, default_rules, load_rules, CompiledRule, PROJECT_RULES_REL,
};
use crate::librarian::derived::chunk::{build_chunks, ChunkRow};
use crate::librarian::identity::grammar::{extract, Citation, Reference};
use crate::librarian::identity::index::{DocInput, IndexProblem, KeyIndex, Resolution};
use crate::librarian::identity::key::{is_folder_index, key_of, Key, KeyError};
use crate::librarian::identity::key_space::{KeySpace, KEY_SPACE_FILE_REL};
use crate::librarian::identity::repo_name::{self, RepoName, REPO_FILE_REL};
use crate::librarian::kg::ontology::{classify_relation_label, EdgeOrigin};
use crate::librarian::lifecycle::anchor::document::{
    in_scope as doc_anchor_in_scope, read_doc_anchors,
};
use crate::librarian::lifecycle::anchor::Anchor;
use crate::librarian::lifecycle::entry::parse_entry;
use crate::librarian::lifecycle::layout::{place, Role};
use crate::librarian::lifecycle::relations::{rel_of_label, relation_labels};
use crate::librarian::lifecycle::schema::{parse_schema, FieldType};
use crate::librarian::statements::Validity;
use crate::librarian::text::event_text::{
    content_digest, parse_event_sections_spanned, EventSpan, EventText,
};
use crate::librarian::tools::doctor::{parse_declaration, Declaration};
use crate::librarian::tools::link_scan::extract::entry_sections;
use crate::markdown::frontmatter::{self, Frontmatter};

/// Names the version of the parse logic: [`parse_document`] and everything it calls (frontmatter,
/// entry sections, the citation grammar, chunking, metadata derivation, event sections
/// (`parse_event_sections_spanned`), the relation paragraphs (`lifecycle::relations`'s
/// `relation_labels` and `rel_of_label`), the entry document (`lifecycle::entry::parse_entry` and
/// the text of its `Validity`), and the augmentation declaration
/// (`tools::doctor::parse_declaration`)) and the shape the parse cache stores. It is part of the
/// parse cache's key, so a cached row from another version is never read. A change to any of
/// those functions that changes what they give for some text changes cached facts.
///
/// Bump it whenever the parse of some text changes. The test
/// `the_parse_of_a_pinned_corpus_is_tied_to_parser_version` fails when it should have been.
///
/// It is also the key of the git-history cache (`history_meta.parser_version`): a change to a
/// rule of the history walk, or to `RENAME_THRESHOLD` or `RENAME_LIMIT` of `git::diff_trees`,
/// leaves history walked under the old rule in place at the same commit unless it is bumped.
///
/// The derived reader treats it as its only check of the code that wrote an index
/// (`reader::open_fresh` rebuilds an index whose `history_meta.parser_version` differs, and
/// otherwise keeps it at the same commit). So bump it on any change to a value the derived index
/// stores: the parse, the history walk, the key index's problem rules, `store_document`, the
/// `document.owner_key` column, the entry fields. A change that alters no stored value needs no
/// bump. A stored value changed without a bump now survives every proportional refresh, until the
/// next full build.
///
/// Reserving a frontmatter key (`log`, 2026-11-17) changes what an entry stores, so it needed a bump.
/// Knowledge Graph substrate (`anchor`, `edge.origin`/`canonical_rel`/`direction`, `frontmatter_ref`,
/// prose de-contamination, 2026-12-24) changes stored `edge` and `anchor` rows, so bumped to `"4"`.
pub const PARSER_VERSION: &str = "4";

/// The chunk grain, fixed: 2048 characters (512 tokens). It is
/// not read from `.codescout/project.toml`, which is not committed.
const CHUNK_CHARS: usize = 2048;

/// The repo name used when the commit holds no `.codescout/repo.toml`.
const UNCONFIRMED_NAME: &str = "repo";
/// The `checkout.name_source` of a name the commit's `.codescout/repo.toml` gave.
pub(crate) const NAME_COMMITTED: &str = "committed";
const NAME_UNCONFIRMED: &str = "unconfirmed";

/// Where the rules came from: the commit's own file, then the compiled-in defaults.
const RULES_SOURCE: &str = "committed+builtin";

/// `parse_note` of a document whose frontmatter did not parse.
const PARSE_NOTE_FRONTMATTER_ERROR: &str = "frontmatter_error";

/// The tables a build rewrites. `parse_cache` is not here: it caches parse products and is no
/// part of the answer. The history tables (`history_meta`, `doc_history`) are not here either:
/// the history walk owns them.
pub(super) const DERIVED_TABLES: [&str; 12] = [
    "anchor",
    "checkout",
    "document",
    "entry",
    "edge",
    "chunk",
    "problem",
    "skipped",
    "event",
    "entry_doc",
    "augmentation",
    "worktree_layer",
];

/// What one build reads: a commit of a repository, the rules, and the key space.
///
/// [`BuildInput::from_commit`] is the only way to make one. The rules and the key space are read
/// from the commit itself, so no caller can pair a commit with rules or a key space of another
/// source. A struct literal from outside the `derived` module does not compile:
///
/// ```compile_fail,E0451
/// use codescout::librarian::derived::build::BuildInput;
///
/// fn make() {
///     let _input: BuildInput<'_> = BuildInput { ..todo!() };
/// }
/// ```
///
/// The block names no field, so a renamed, added or retyped field cannot change the reason it
/// fails: struct-update syntax is refused whenever any field is private.
///
/// The constructor compiles from outside the module:
///
/// ```no_run
/// use codescout::librarian::derived::build::BuildInput;
///
/// fn make(
///     repo: &git2::Repository,
///     commit: &git2::Commit,
///     root: &std::path::Path,
/// ) -> anyhow::Result<()> {
///     let input = BuildInput::from_commit(repo, commit, root)?;
///     let _rules = input.rules();
///     Ok(())
/// }
/// ```
pub struct BuildInput<'a> {
    pub(super) repo: &'a git2::Repository,
    pub(super) commit: &'a git2::Commit<'a>,
    /// Recorded in the `checkout` row and read from nowhere: the build never opens a path.
    pub(super) root: &'a Path,
    pub(super) rules: Vec<CompiledRule>,
    pub(super) space: KeySpace,
    /// Whether the build gets the git history ([`history_step`]).
    history: bool,
}

impl<'a> BuildInput<'a> {
    /// The input of `commit`: its rules ([`rules_from_commit`]) and its key space
    /// ([`key_space_from_commit`]). An error from either read passes through unchanged.
    pub fn from_commit(
        repo: &'a git2::Repository,
        commit: &'a git2::Commit<'a>,
        root: &'a Path,
    ) -> anyhow::Result<Self> {
        let rules = rules_from_commit(repo, commit)?;
        let space = key_space_from_commit(repo, commit)?;
        Ok(Self {
            repo,
            commit,
            root,
            rules,
            space,
            history: true,
        })
    }

    /// This input for an index whose reader never asks for the git history: the history tables stay
    /// empty, and no walk is paid for.
    pub(super) fn without_history(self) -> Self {
        Self {
            history: false,
            ..self
        }
    }

    /// The classification rules the build uses: the commit's own, then the built-in defaults.
    pub fn rules(&self) -> &[CompiledRule] {
        &self.rules
    }

    /// The digest of everything besides the documents' own text that decides what a build stores:
    /// the SHA-256 (lowercase hex) of these fields in this order, each followed by a NUL byte: the
    /// schema version, `parser_version` (the one of the [`Parser`] the build runs with), the hash of
    /// the rules ([`incremental::rules_hash`]), `present:<text>` or `absent` for the commit's
    /// `.codescout/key-space.toml`, the repo name and its name source (`committed` or
    /// `unconfirmed`). `.codescout/repo.toml` and `.codescout/librarian.toml` enter through the
    /// name and the rules they give, and the key space through its own text, so a comment edit of
    /// it counts as a change (the cost is one full build).
    ///
    /// Two inputs with one digest store the same rows from the same documents; a refresh that keeps
    /// rows built under an older digest would keep rows built under other inputs (E4b1-R6). No path
    /// of a clone and no commit id is part of it: two clones of one commit digest equal.
    pub(super) fn inputs_digest(&self, parser_version: &str) -> anyhow::Result<String> {
        let space = match blob_text(self.repo, self.commit, KEY_SPACE_FILE_REL)? {
            Some(text) => format!("present:{text}"),
            None => "absent".to_owned(),
        };
        let (name, name_source) = repo_name_of(self.repo, self.commit)?;
        let mut hasher = Sha256::new();
        for field in [
            SCHEMA_VERSION.to_string().as_str(),
            parser_version,
            incremental::rules_hash(&self.rules).as_str(),
            space.as_str(),
            name.as_str(),
            name_source,
        ] {
            hasher.update(field.as_bytes());
            hasher.update([0_u8]);
        }
        Ok(format!("{:x}", hasher.finalize()))
    }
}

/// How an update got the git history it stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistoryWork {
    /// A full walk of the first-parent line. A full build always does this.
    #[default]
    Walked,
    /// The stored history was walked from this commit and kept as it is.
    Reused,
    /// The stored history was extended by the `commits` first-parent commits between the stored
    /// commit and this one.
    Extended { commits: usize },
    /// The input asked for none ([`BuildInput::without_history`]).
    Skipped,
}
/// Why a refresh rewrote every table instead of rereading the changed documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullReason {
    /// A build of a commit from scratch ([`build_full`]), which never plans.
    Build,
    /// The index holds no `checkout` row: nothing was built into it yet.
    NoCheckout,
    /// The stored inputs digest ([`BuildInput::inputs_digest`]) is not the new one: the rows were
    /// built under other rules, another key space, another repo name, schema or parser.
    InputsChanged,
    /// The stored commit, or its tree, or an object the diff from it reads, is not in the object
    /// database (garbage-collected, or a partial clone).
    CommitUnreadable,
    /// A path of the change (either side of the diff, either working-tree layer, or a document a
    /// changed sidecar marks) is not valid UTF-8, or holds `\` or U+FFFD: the scan spells such
    /// names lossily, so one spelling can name two files and a reread by spelling would be wrong.
    UnspellablePath,
    /// The stored base changed between the plan and the write (another refresh wrote first).
    BaseMoved,
}

/// How a refresh got the rows it stored: every table rewritten, or the changed documents reread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshWork {
    /// Every table rewritten, and why.
    Full(FullReason),
    /// The `reread` documents' paths read again; the other rows kept.
    Incremental { reread: usize },
}

impl Default for RefreshWork {
    /// A full build: what [`build_full`] does.
    fn default() -> Self {
        RefreshWork::Full(FullReason::Build)
    }
}

/// What one build stored: the rows of each table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BuildReport {
    pub documents: usize,
    pub entries: usize,
    pub edges: usize,
    pub chunks: usize,
    pub skipped: usize,
    pub problems: usize,
    /// What git says changed between the commit an update started from and the one it indexed;
    /// `None` for a full build, and for an update whose diff could not be taken. Nothing stored
    /// depends on it.
    pub changes: Option<ChangeCounts>,
    /// How the git history was obtained. Nothing stored depends on it.
    pub history: HistoryWork,
    /// How the rows were obtained: every table rewritten, and why, or the changed documents
    /// reread. Nothing stored depends on it.
    pub work: RefreshWork,
}

/// The `.md` files a git diff between two commits reports, by kind of change. A rename counts
/// once, as a rename, and not as an addition and a deletion, as long as the commit deletes at most
/// `RENAME_LIMIT` files of any kind (a constant in `crate::git`): past that, git compares each
/// added file with only the first `RENAME_LIMIT + 1` deleted ones, and a rename whose old file is
/// not among them counts as an addition and a deletion. The counts depend on the two trees alone:
/// the diff sets its rename options itself, so a repo's or the machine's git config
/// (`diff.renameLimit`, `diff.renames`) changes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChangeCounts {
    pub added: usize,
    pub modified: usize,
    pub deleted: usize,
    pub renamed: usize,
}

/// The classification rules of `commit`: its `.codescout/librarian.toml` blob (when present),
/// then the built-in defaults, so a committed rule wins as `classify` takes the first match.
///
/// No configuration path is taken and none is read: a machine-global rule has no way in. A rules
/// file that does not parse, or is a symlink in the commit, is an error naming the file.
pub fn rules_from_commit(
    repo: &git2::Repository,
    commit: &git2::Commit,
) -> anyhow::Result<Vec<CompiledRule>> {
    let mut rules = match blob_text(repo, commit, PROJECT_RULES_REL)? {
        Some(text) => load_rules(&text)
            .with_context(|| format!("reading {PROJECT_RULES_REL} in {}", commit.id()))?,
        None => Vec::new(),
    };
    rules.extend(default_rules()?);
    Ok(rules)
}

/// The key space of `commit`: its `.codescout/key-space.toml` blob, or the empty rule (nothing is
/// outside the key space) when the commit holds none. A file that does not parse, or is a
/// symlink in the commit, is an error naming the file.
pub fn key_space_from_commit(
    repo: &git2::Repository,
    commit: &git2::Commit,
) -> anyhow::Result<KeySpace> {
    match blob_text(repo, commit, KEY_SPACE_FILE_REL)? {
        Some(text) => KeySpace::from_text(&text)
            .with_context(|| format!("reading {KEY_SPACE_FILE_REL} in {}", commit.id())),
        None => Ok(KeySpace::empty()),
    }
}

/// Rebuild every derived table from `input.commit` in one transaction: an error leaves the
/// previous contents as they were.
///
/// Scan the commit; name the repo from the commit's own `repo.toml`; build the key index over
/// the whole tree; parse each document on its own (frontmatter, metadata, entries, citations,
/// chunks), all of them before the write transaction opens; then resolve each document's
/// citations against the index and write the rows. Rows go in path order, and nothing stored
/// depends on a clock, a random value or where a clone lies.
///
/// Every document is parsed afresh and the parse cache is never read, so this is the oracle the
/// incremental [`update`](super::incremental::update) is held to. It does write the cache, so an
/// update right after it reuses what it parsed.
pub fn build_full(conn: &mut Connection, input: &BuildInput) -> anyhow::Result<BuildReport> {
    rebuild(conn, input, &Parser::PRODUCTION, false, None)
}

/// How a build parses a document, as a value so that a test can count parse calls or pretend the
/// parse logic changed. Production uses [`Parser::PRODUCTION`] and nothing else.
pub(super) struct Parser<'a> {
    /// Stored in every cache row and part of the cache key.
    pub(super) version: &'a str,
    pub(super) parse: &'a dyn Fn(&str, &str, &[CompiledRule]) -> ParsedDocument,
}

impl Parser<'static> {
    pub(super) const PRODUCTION: Parser<'static> = Parser {
        version: PARSER_VERSION,
        parse: &parse_document,
    };
}

/// The full write path (every table rewritten) of `build_full` and of a refresh that goes full:
/// they differ only in whether a document's parse products may come from the cache
/// (`reuse_cache`) and in `changes`, the counts an update reports.
///
/// The key index is built over the whole tree and every document's citations are resolved
/// against it on every call, so a document that did not change still gets the edges the new
/// tree gives it.
pub(super) fn rebuild(
    conn: &mut Connection,
    input: &BuildInput,
    parser: &Parser,
    reuse_cache: bool,
    changes: Option<ChangeCounts>,
) -> anyhow::Result<BuildReport> {
    rebuild_from(
        conn,
        input,
        parser,
        reuse_cache,
        changes,
        &|| scan_commit(input.repo, input.commit, &input.space),
        &[],
    )
}

/// [`rebuild`] with the scan of the commit passed in, so that a test can hand the build the same
/// files in another order and see that nothing stored depends on it. `scan` runs once, after the
/// repo name is read, as the scan always did; production passes [`scan_commit`] and nothing else,
/// except a refresh that goes full (`refresh::refresh`), which passes the commit's scan with its
/// working-tree layer (empty for a refresh to the commit alone) laid over it.
///
/// It reports `work = Full(Build)`; a refresh that goes full sets its own reason on the report.
///
/// `layer` is what `worktree_layer` stores: one row per working-tree file laid over the commit,
/// and empty for a build of the commit alone.
pub(super) fn rebuild_from(
    conn: &mut Connection,
    input: &BuildInput,
    parser: &Parser,
    reuse_cache: bool,
    changes: Option<ChangeCounts>,
    scan: &dyn Fn() -> anyhow::Result<Vec<ScannedFile>>,
    layer: &[LayerRow],
) -> anyhow::Result<BuildReport> {
    let (name, name_source) = repo_name_of(input.repo, input.commit)?;

    // Every parse, every cache read and every sidecar read happens here and not inside the write
    // transaction: the write lock is held for the deletes and inserts alone.
    let prepared = prepare(conn, input, parser, reuse_cache, scan()?)?;

    // `build` keeps no text, so one document's copy lives only while it is read.
    let index = KeyIndex::build(
        name.clone(),
        prepared.documents.iter().map(|d| DocInput {
            rel_path: d.rel_path.clone(),
            text: d.text.clone(),
        }),
    );

    let (walked, history_work) = history_step(conn, input, reuse_cache)?;

    // What the rows were built under: the digest of the inputs besides the documents' own text,
    // with the parser this build runs (a test parser has its own version).
    let inputs_digest = input
        .inputs_digest(parser.version)
        .context("digesting the build's inputs")?;

    let tx = conn.transaction()?;
    for table in DERIVED_TABLES {
        tx.execute(&format!("DELETE FROM {table}"), [])?;
    }
    tx.execute(
        "INSERT INTO checkout (root, repo_name, name_source, rules_source, commit_sha, \
         inputs_digest) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            input.root.to_string_lossy(),
            name.as_str(),
            name_source,
            RULES_SOURCE,
            input.commit.id().to_string(),
            inputs_digest
        ],
    )?;
    store_layer(&tx, layer)?;

    let mut report = BuildReport {
        changes,
        history: history_work,
        work: RefreshWork::Full(FullReason::Build),
        ..BuildReport::default()
    };
    let collection_schemas = collection_schemas_from_prepared(&prepared);
    store_prepared(
        &tx,
        &prepared,
        &index,
        &collection_schemas,
        true,
        &mut report,
    )?;
    incremental::sync_cache(&tx, &prepared.parsed).context("writing the parse cache")?;
    // Under the write lock the reuse is checked again: another writer may have stored another
    // commit's history since the check above.
    history::settle(&tx, input.repo, input.commit, walked.as_ref())
        .context("writing the git history")?;
    tx.commit()?;
    Ok(report)
}

/// What a write stores of some scanned files, made before its write transaction opens: the
/// documents (in the order given) with their parse products, the skips (sorted), each document's
/// augmentation row, and the problems its sidecar gives.
pub(super) struct Prepared {
    pub(super) documents: Vec<Document>,
    pub(super) skipped: Vec<(String, &'static str)>,
    /// One per document, in its order.
    pub(super) parsed: Vec<Parsed>,
    augmentations: Vec<Option<AugmentationRow>>,
    sidecar_problems: Vec<ProblemRow>,
}

/// Split `files` into documents and skips, take each document's parse products from the cache
/// (when `reuse_cache`) or parse it, and read each document's sidecar from the commit. It reads
/// `conn` and writes nothing, so it runs before the write transaction opens.
pub(super) fn prepare(
    conn: &Connection,
    input: &BuildInput,
    parser: &Parser,
    reuse_cache: bool,
    files: Vec<ScannedFile>,
) -> anyhow::Result<Prepared> {
    let mut documents: Vec<Document> = Vec::new();
    let mut skipped: Vec<(String, &'static str)> = Vec::new();
    for file in files {
        match file.text {
            Ok(text) => documents.push(Document {
                rel_path: file.rel_path,
                sha256: file.sha256,
                text,
            }),
            Err(skip) => skipped.push((file.rel_path, skip.reason())),
        }
    }
    // Sorted by the pair: two reasons for one lossy path are two rows, in a fixed order.
    skipped.sort();

    let rules_hash = incremental::rules_hash(&input.rules);
    let mut parsed: Vec<Parsed> = Vec::with_capacity(documents.len());
    for doc in &documents {
        let key = CacheKey {
            sha256: doc.sha256.clone(),
            rel_path: doc.rel_path.clone(),
            rules_hash: rules_hash.clone(),
            parser_version: parser.version.to_owned(),
        };
        let cached = if reuse_cache {
            incremental::load(conn, &key)
                .with_context(|| format!("reading the parse cache for {}", doc.rel_path))?
        } else {
            None
        };
        parsed.push(match cached {
            Some(products) => Parsed::cached(key, products),
            None => {
                let products = (parser.parse)(&doc.rel_path, &doc.text, &input.rules);
                Parsed::fresh(key, products)
                    .with_context(|| format!("encoding the parse cache row of {}", doc.rel_path))?
            }
        });
    }

    // The sidecars are read from the commit: the shape is not cached (a sidecar is another blob,
    // so an edit to it alone must be seen), and the problems this finds join the entry documents'
    // problems when the rows are stored.
    let mut sidecar_problems: Vec<ProblemRow> = Vec::new();
    let augmentations: Vec<Option<AugmentationRow>> = documents
        .iter()
        .zip(&parsed)
        .map(|(doc, parsed)| {
            read_augmentation(
                input.repo,
                input.commit,
                doc,
                &parsed.products.augmentation,
                &mut sidecar_problems,
            )
        })
        .collect();
    Ok(Prepared {
        documents,
        skipped,
        parsed,
        augmentations,
        sidecar_problems,
    })
}

/// Extract `collection_dir -> Option<CollectionKgFacts>` from `prepared`, picking the first
/// folder-index readme in path order for each collection directory (matching `LifecycleTree::build`
/// regardless of scan order).
pub(super) fn collection_schemas_from_prepared(
    prepared: &Prepared,
) -> BTreeMap<String, Option<CollectionKgFacts>> {
    let mut readmes: Vec<(&str, &CollectionReadmeFacts)> = prepared
        .documents
        .iter()
        .zip(&prepared.parsed)
        .filter_map(|(doc, parsed)| {
            parsed
                .products
                .collection_readme
                .as_ref()
                .map(|r| (doc.rel_path.as_str(), r))
        })
        .collect();
    readmes.sort_by(|a, b| a.0.cmp(b.0));
    let mut out = BTreeMap::new();
    for (_, facts) in readmes {
        out.entry(facts.collection_dir.clone())
            .or_insert_with(|| facts.kg.clone());
    }
    out
}

/// Store the rows of `prepared` and count them: each document's rows ([`store_document`], its
/// citations resolved against `index`) and its augmentation row, the key index's own problems
/// when `index_problems`, the problems one document alone decides, and the skips. A refresh that
/// keeps the key index's problem rows passes `index_problems = false`.
pub(super) fn store_prepared(
    tx: &Connection,
    prepared: &Prepared,
    index: &KeyIndex,
    collection_schemas: &BTreeMap<String, Option<CollectionKgFacts>>,
    index_problems: bool,
    report: &mut BuildReport,
) -> anyhow::Result<()> {
    let mut document_problems = prepared.sidecar_problems.clone();
    for ((doc, parsed), augmentation) in prepared
        .documents
        .iter()
        .zip(&prepared.parsed)
        .zip(&prepared.augmentations)
    {
        let collection_kg = match place(&doc.rel_path) {
            Some(Ok(p)) if p.role == Role::Entry => collection_schemas
                .get(&p.collection_dir)
                .and_then(Option::as_ref),
            _ => None,
        };
        store_document(tx, doc, &parsed.products, index, collection_kg, report)
            .with_context(|| format!("storing {}", doc.rel_path))?;
        if let Some(row) = augmentation {
            store_augmentation(tx, row)
                .with_context(|| format!("storing the augmentation of {}", doc.rel_path))?;
        }
        document_problems.extend(entry_problem(doc, &parsed.products));
    }
    if index_problems {
        for problem in index.problems() {
            insert_problem(tx, report, problem_row(problem))?;
        }
    }
    // The problems that one document alone decides (not the key index): one list, sorted by
    // `(kind, key, rel_paths)` so that the order does not depend on the scan, stored after the
    // index's own rows. A later source of such a problem pushes its rows onto this list.
    document_problems.sort();
    for problem in document_problems {
        insert_problem(tx, report, problem)?;
    }
    for (rel_path, reason) in &prepared.skipped {
        // `OR IGNORE`: the same pair twice is one row, and only a stored row is counted.
        report.skipped += tx
            .prepare_cached("INSERT OR IGNORE INTO skipped (rel_path, reason) VALUES (?1, ?2)")?
            .execute(params![rel_path, reason])?;
    }
    Ok(())
}

/// The git history step of a write, run before its write transaction: a walk reads the object
/// database and takes as long as the repository is deep. A refresh (`reuse_cache`) at the commit,
/// parse version and shallow state the stored history was walked from keeps it (`None`); one
/// whose stored commit is on the first-parent line behind this commit extends it by the new
/// segment; any other walks in full, and `build_full` (`!reuse_cache`) never reuses anything.
/// An input [without history](BuildInput::without_history) does none of it.
/// `history::extend` opens its own read transaction on `conn`, so this cannot run inside a write
/// transaction; `history::settle` finishes the step under the write lock.
pub(super) fn history_step(
    conn: &Connection,
    input: &BuildInput,
    reuse_cache: bool,
) -> anyhow::Result<(Option<history::History>, HistoryWork)> {
    let walk = || history::walk(input.repo, input.commit).context("walking the git history");
    Ok(if !input.history {
        (None, HistoryWork::Skipped)
    } else if !reuse_cache {
        (Some(walk()?), HistoryWork::Walked)
    } else if history::reusable(conn, input.repo, input.commit)? {
        (None, HistoryWork::Reused)
    } else if let Some((extended, commits)) =
        history::extend(conn, input.repo, input.commit).context("extending the git history")?
    {
        (Some(extended), HistoryWork::Extended { commits })
    } else {
        (Some(walk()?), HistoryWork::Walked)
    })
}

/// Insert the `worktree_layer` rows `layer`; the caller holds the write transaction and has
/// emptied the table.
pub(super) fn store_layer(tx: &Connection, layer: &[LayerRow]) -> anyhow::Result<()> {
    for row in layer {
        tx.prepare_cached(
            "INSERT INTO worktree_layer (rel_path, state, sha256) VALUES (?1, ?2, ?3)",
        )?
        .execute(params![row.rel_path, row.state, row.sha256])
        .with_context(|| format!("storing the working-tree layer row of {}", row.rel_path))?;
    }
    Ok(())
}

/// One indexed markdown file of the commit (or of the working tree laid over it).
pub(super) struct Document {
    pub(super) rel_path: String,
    pub(super) sha256: String,
    pub(super) text: String,
}

/// The repo name of `commit`: its `.codescout/repo.toml` blob (`committed`), or the literal
/// `repo` (`unconfirmed`) when it has none. Never a suggestion from the file system.
pub(crate) fn repo_name_of(
    repo: &git2::Repository,
    commit: &git2::Commit,
) -> anyhow::Result<(RepoName, &'static str)> {
    match blob_text(repo, commit, REPO_FILE_REL)? {
        Some(text) => {
            let name = repo_name::parse_text(&text)
                .with_context(|| format!("reading {REPO_FILE_REL} in {}", commit.id()))?;
            Ok((name, NAME_COMMITTED))
        }
        None => Ok((
            RepoName::parse(UNCONFIRMED_NAME).context("the fallback repo name")?,
            NAME_UNCONFIRMED,
        )),
    }
}

/// The columns of a `document` row that the text and the rules decide.
#[derive(Debug, Clone, PartialEq)]
pub struct DocMetadata {
    pub kind: String,
    pub status: String,
    pub time_scope: Option<String>,
    pub confidence: f64,
    pub title: Option<String>,
    /// Sorted.
    pub owners: Vec<String>,
    /// Sorted.
    pub tags: Vec<String>,
    pub topic: Option<String>,
}

/// One defined entry: its heading line and the last line of its section, in file lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryRow {
    pub token: String,
    pub level: usize,
    pub heading_line: u32,
    pub end_line: u32,
}

/// One event section of a document: where it sits (file lines) and the event the text holds.
/// `source_json` and `payload_json` are `serde_json::to_string` of the parsed values (key order as
/// written); `mutates` is a JSON array of the forms on the section's `**Mutates:**` line. Events
/// are keyed by `(rel_path, heading_line)`, so two sections with one id are two rows (E2-R7).
#[derive(Debug, Clone, PartialEq)]
pub struct DerivedEventRow {
    pub heading_line: u32,
    pub end_line: u32,
    pub event_id: String,
    pub kind: String,
    pub created_at_ms: i64,
    pub author: Option<String>,
    pub anchor_commit: Option<String>,
    pub head_commit: Option<String>,
    pub parent: Option<String>,
    pub resolves: Option<String>,
    pub source_json: Option<String>,
    pub mutates: Vec<String>,
    pub payload_json: String,
}

/// One parsed frontmatter `anchors:` item stored in the `anchor` table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivedAnchorRow {
    pub target_path: String,
    pub target_fragment: Option<String>,
    pub kind: String,
    pub anchor_scope: String,
    pub recorded_sha256: Option<String>,
}

/// KG schema extensions declared by a valid collection readme: custom `relations:` names and
/// `FieldType::Ref` frontmatter fields (`field_name -> many`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionKgFacts {
    pub custom_relations: BTreeSet<String>,
    pub ref_fields: BTreeMap<String, bool>,
}

/// Readme-level KG parse product for a folder-index file placed at `Role::CollectionReadme`.
/// `kg` is `None` when the readme's frontmatter or schema fails to parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionReadmeFacts {
    pub collection_dir: String,
    pub kg: Option<CollectionKgFacts>,
}

/// Everything one document's text and path give, whatever else is in the tree. Resolution is not
/// here: an edge's resolution depends on every other document, so it is computed over the whole
/// tree after all documents are parsed. This is what the parse cache holds.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedDocument {
    pub metadata: DocMetadata,
    pub parse_note: Option<String>,
    pub entries: Vec<EntryRow>,
    pub citations: Vec<Citation>,
    /// `chunk_id` is filled by [`chunk_id`]; `artifact_id` is the document's `rel_path`.
    pub chunks: Vec<ChunkRow>,
    /// The event sections, in document order.
    pub events: Vec<DerivedEventRow>,
    /// Line (whole document) -> canonical `rel` of the relation paragraph the line lies in, for
    /// every such line outside every event section; see `relation_rels`.
    pub relation_rels: BTreeMap<u32, String>,
    /// Whether the document is an entry document, and the fields its `entry_doc` row holds.
    pub entry_doc: EntryDoc,
    /// True when the document is a parsed entry carrying an `archived:` date.
    pub entry_archived: bool,
    /// Parsed `anchors:` rows (from parsed box entries and in-scope specs/plans).
    pub anchors: Vec<DerivedAnchorRow>,
    /// Collection-readme KG declarations when `rel_path` is a `Role::CollectionReadme` folder index.
    pub collection_readme: Option<CollectionReadmeFacts>,
    /// What the frontmatter's `expects_augmentation:` declares (E2-R9). The sidecar a declaration
    /// names is not part of the parse: it is another blob, read from the commit by the build.
    pub augmentation: AugmentationDecl,
    /// The digest of the text outside the event sections ([`content_digest`]): what a `reviewed`
    /// event records and freshness compares.
    pub content_digest: String,
}

/// What a document's `expects_augmentation:` frontmatter value says, as
/// `tools::doctor::parse_declaration` reads it. `None` is no key, an explicit false, or a
/// frontmatter that did not parse; `Unparseable` is a value that declares nothing readable, which
/// is a reported problem (`augmentation_unparseable`), never `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AugmentationDecl {
    None,
    /// `sidecar` is the path as the author wrote it (trimmed); `None` for `true`.
    Declared {
        sidecar: Option<String>,
    },
    Unparseable,
}

/// The [`AugmentationDecl`] of a document's frontmatter (`None`: no frontmatter, or one that did
/// not parse).
fn augmentation_decl_of(fm: Option<&Frontmatter>) -> AugmentationDecl {
    let declaration = fm
        .and_then(|fm| fm.extra.get("expects_augmentation"))
        .map(parse_declaration);
    match declaration {
        Option::None | Some(Declaration::Absent) => AugmentationDecl::None,
        Some(Declaration::Declared { sidecar }) => AugmentationDecl::Declared { sidecar },
        Some(Declaration::Unparseable) => AugmentationDecl::Unparseable,
    }
}

/// The columns of an `entry_doc` row, as stored. Dates are `%Y-%m-%d`; `valid` is the text of the
/// validity class (`invariant`, `dated <d>` or `conditional — <c>`); `fields_json` is the JSON
/// object of every frontmatter key that is not an entry key (top-level keys sorted; a nested
/// object keeps the order written) (E2-R8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryDocRow {
    pub entry_kind: String,
    pub status_since: String,
    pub created: String,
    pub closed: Option<String>,
    pub revisit_by: Option<String>,
    pub valid: Option<String>,
    pub fields_json: String,
}

/// What a document's frontmatter says about being an entry document. It is one when the
/// frontmatter parses and has a non-null `entry_kind`; it then either reads as an entry
/// ([`EntryDoc::Parsed`], one `entry_doc` row) or does not ([`EntryDoc::Unparsed`], an
/// `entry_unparsed` problem row and no `entry_doc` row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryDoc {
    NotAnEntry,
    Unparsed,
    Parsed(EntryDocRow),
}

/// Whether a frontmatter makes its document an entry document: a non-null `entry_kind`. One rule
/// for the build's [`EntryDoc`] and for `at_commit::entry_log_at`.
pub(super) fn is_entry_frontmatter(fm: &Frontmatter) -> bool {
    !matches!(
        fm.extra.get("entry_kind"),
        None | Some(serde_json::Value::Null)
    )
}

/// The [`EntryDoc`], `entry_archived`, and parsed `anchors` of a document's frontmatter.
fn entry_facts_of(
    rel_path: &str,
    text: &str,
    fm: Option<&Frontmatter>,
) -> (EntryDoc, bool, Vec<DerivedAnchorRow>) {
    let map_anchors = |anchors: Vec<Anchor>| -> Vec<DerivedAnchorRow> {
        anchors
            .into_iter()
            .map(|a| DerivedAnchorRow {
                target_path: a.target.path().to_owned(),
                target_fragment: a.target.fragment(),
                kind: a.target.kind().to_owned(),
                anchor_scope: a.target.scope().as_str().to_owned(),
                recorded_sha256: Some(a.hash),
            })
            .collect()
    };
    let Some(fm) = fm else {
        return (EntryDoc::NotAnEntry, false, Vec::new());
    };
    if !is_entry_frontmatter(fm) {
        let anchors = if doc_anchor_in_scope(rel_path) {
            map_anchors(read_doc_anchors(text).anchors)
        } else {
            Vec::new()
        };
        return (EntryDoc::NotAnEntry, false, anchors);
    }
    let Ok(meta) = parse_entry(fm) else {
        return (EntryDoc::Unparsed, false, Vec::new());
    };
    let archived = fm
        .extra
        .contains_key(crate::librarian::lifecycle::entry::KEY_ARCHIVED);
    let anchors = map_anchors(meta.anchors);
    let date = |d: chrono::NaiveDate| d.format("%Y-%m-%d").to_string();
    let doc = EntryDoc::Parsed(EntryDocRow {
        entry_kind: meta.entry_kind,
        status_since: date(meta.status_since),
        created: date(meta.created),
        closed: meta.closed.map(date),
        revisit_by: meta.revisit_by.map(date),
        valid: meta.valid.as_ref().map(validity_text),
        // `Value::Object` of the sorted fields: the JSON `serde_json::to_string(&meta.fields)`
        // writes, without a `Result` that cannot be an `Err` for string keys.
        fields_json: serde_json::Value::Object(meta.fields.into_iter().collect()).to_string(),
    });
    (doc, archived, anchors)
}

/// Extract [`CollectionReadmeFacts`] for `rel_path` when it is a folder-index collection readme.
pub(super) fn collection_readme_of(
    rel_path: &str,
    fm: Option<&Frontmatter>,
) -> Option<CollectionReadmeFacts> {
    if !is_folder_index(rel_path) {
        return None;
    }
    let Some(Ok(p)) = place(rel_path) else {
        return None;
    };
    if p.role != Role::CollectionReadme {
        return None;
    }
    let kg = fm
        .and_then(|f| parse_schema(f).ok())
        .map(|schema| CollectionKgFacts {
            custom_relations: schema.relations.keys().cloned().collect(),
            ref_fields: schema
                .fields
                .into_iter()
                .filter_map(|(k, ty)| match ty {
                    FieldType::Ref { many, .. } => Some((k, many)),
                    _ => None,
                })
                .collect(),
        });
    Some(CollectionReadmeFacts {
        collection_dir: p.collection_dir,
        kg,
    })
}

/// The text of a validity class, in the form `**Valid:**` takes. (`tools/context.rs` renders the
/// same three forms inline, in a match that also handles a parse error.)
fn validity_text(valid: &Validity) -> String {
    match valid {
        Validity::Invariant => "invariant".to_owned(),
        Validity::Dated(d) => format!("dated {d}"),
        Validity::Conditional { condition } => format!("conditional — {condition}"),
    }
}

/// Parse one document: a pure function of its path, its text and the rules.
///
/// A frontmatter block that does not parse is not an error: the document is indexed with no
/// frontmatter, its whole text as the body, and `parse_note = "frontmatter_error"`. Entries and
/// citations are read from the whole text (both skip a valid frontmatter block themselves);
/// chunks are cut from the body and carry file lines. Event sections are read from the whole text
/// and carry file lines too.
pub fn parse_document(rel_path: &str, text: &str, rules: &[CompiledRule]) -> ParsedDocument {
    let (fm, body, parse_note) = match frontmatter::parse(text) {
        Ok((fm, body)) => (fm, body, None),
        Err(_) => (None, text, Some(PARSE_NOTE_FRONTMATTER_ERROR.to_owned())),
    };
    let metadata = derive_metadata(rel_path, fm.as_ref(), body, rules);
    let entries = entry_sections(text)
        .into_iter()
        .map(|s| EntryRow {
            token: s.id,
            level: s.level,
            heading_line: s.heading_line,
            end_line: s.end_line,
        })
        .collect();
    let citations = extract(text);
    // `body` is a suffix of `text` in both arms, which `body_line_offset` requires.
    let line_offset = frontmatter::body_line_offset(text, body);
    let chunks = build_chunks(rel_path, body, CHUNK_CHARS, line_offset)
        .into_iter()
        .map(|mut chunk| {
            chunk.chunk_id = chunk_id(rel_path, chunk.chunk_ix, &chunk.content_hash);
            chunk
        })
        .collect();
    let spanned = parse_event_sections_spanned(text);
    let spans: Vec<EventSpan> = spanned.iter().map(|(_, span)| *span).collect();
    let relation_rels = relation_rels(text, &spans);
    let events = spanned
        .into_iter()
        .map(|(event, span)| event_row(event, span))
        .collect();
    let (entry_doc, entry_archived, anchors) = entry_facts_of(rel_path, text, fm.as_ref());
    let collection_readme = collection_readme_of(rel_path, fm.as_ref());
    let augmentation = augmentation_decl_of(fm.as_ref());
    let content_digest = content_digest(text);
    ParsedDocument {
        metadata,
        parse_note,
        entries,
        citations,
        chunks,
        events,
        relation_rels,
        entry_doc,
        entry_archived,
        anchors,
        collection_readme,
        augmentation,
        content_digest,
    }
}

/// The canonical `rel` of each line of a relation paragraph in `text`, outside every event
/// section in `spans` (E2-R4, E2-R5). The paragraph rule is that of `relation_labels`; a line inside an
/// event section is that event's own text, so its `**Mutates:**` line is no relation of the
/// document (the event's `mutates` column holds it). Which of a line's citations take the rel is
/// decided by the edge insert in [`store_document`], not here.
fn relation_rels(text: &str, spans: &[EventSpan]) -> BTreeMap<u32, String> {
    relation_labels(text)
        .into_iter()
        .filter(|(line, _)| {
            !spans
                .iter()
                .any(|span| (span.heading_line..=span.end_line).contains(line))
        })
        .map(|(line, label)| (line, rel_of_label(&label)))
        .collect()
}

/// The row of one event section. The source and the payload are stored as `serde_json::to_string`
/// of the parsed values (key order as written, `preserve_order`), the `mutates` forms as a list
/// that [`store_document`] writes as a JSON array (E2-R7).
fn event_row(event: EventText, span: EventSpan) -> DerivedEventRow {
    DerivedEventRow {
        heading_line: span.heading_line,
        end_line: span.end_line,
        event_id: event.id,
        kind: event.kind,
        created_at_ms: event.created_at_ms,
        author: event.author,
        anchor_commit: event.anchor_commit,
        head_commit: event.head_commit,
        parent: event.parent,
        resolves: event.resolves,
        source_json: event.source.map(|source| {
            serde_json::to_string(&source).expect("two strings and a JSON value always serialize")
        }),
        mutates: event.mutates,
        payload_json: serde_json::to_string(&event.payload)
            .expect("a JSON value always serializes"),
    }
}

/// A chunk's id: `sha256(rel_path "\n" chunk_ix "\n" content_hash)` in lower-case hex. A pure
/// function of what the chunk is and where it sits, unlike the old `replace_chunks` uuid.
fn chunk_id(rel_path: &str, chunk_ix: usize, content_hash: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(rel_path.as_bytes());
    hasher.update(b"\n");
    hasher.update(chunk_ix.to_string().as_bytes());
    hasher.update(b"\n");
    hasher.update(content_hash.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// The metadata a document gets from its frontmatter and the matching rule.
///
/// Precedence:
///
/// - kind: frontmatter, else the first matching rule, else `unknown`;
/// - status: frontmatter, else the rule's, else `unknown` when the kind is unknown and `draft`
///   when it is not;
/// - time_scope: frontmatter, else the rule's;
/// - confidence: 1.0 when the frontmatter sets a kind, else 0.5;
/// - title: frontmatter, else the first H1 of the body;
/// - tags: the frontmatter's, then each tag of the rule not already there;
/// - owners and topic: the frontmatter's.
///
/// Also:
///
/// - owners and tags are sorted, so a stored row does not depend on the order an author happened
///   to write them in;
/// - a file whose frontmatter fails to parse gets its title from the first H1 of its whole text
///   (it is indexed with no frontmatter and its whole text as the body).
pub(crate) fn derive_metadata(
    rel_path: &str,
    fm: Option<&Frontmatter>,
    body: &str,
    rules: &[CompiledRule],
) -> DocMetadata {
    let rule_match = classify(rules, rel_path);
    let kind = fm
        .and_then(|f| f.kind.clone())
        .or_else(|| rule_match.as_ref().map(|r| r.kind.clone()))
        .unwrap_or_else(|| "unknown".into());
    let status = fm
        .and_then(|f| f.status.clone())
        .or_else(|| rule_match.as_ref().and_then(|r| r.status.clone()))
        .unwrap_or_else(|| {
            if kind == "unknown" {
                "unknown".into()
            } else {
                "draft".into()
            }
        });
    let time_scope = fm
        .and_then(|f| f.time_scope.clone())
        .or_else(|| rule_match.as_ref().and_then(|r| r.time_scope.clone()));
    let confidence = if fm.and_then(|f| f.kind.as_ref()).is_some() {
        1.0
    } else {
        0.5
    };
    let title = fm.and_then(|f| f.title.clone()).or_else(|| first_h1(body));
    let mut owners = fm.map(|f| f.owners.clone()).unwrap_or_default();
    owners.sort();
    let mut tags = fm.map(|f| f.tags.clone()).unwrap_or_default();
    if let Some(rule) = rule_match.as_ref() {
        for tag in &rule.tags {
            if !tags.contains(tag) {
                tags.push(tag.clone());
            }
        }
    }
    tags.sort();
    let topic = fm.and_then(|f| f.topic.clone());
    DocMetadata {
        kind,
        status,
        time_scope,
        confidence,
        title,
        owners,
        tags,
        topic,
    }
}

/// Write one document's rows (document, entries, events, entry_doc, edges, anchors, chunks) and
/// count them; the report has no count for events or anchors.
fn store_document(
    conn: &Connection,
    doc: &Document,
    parsed: &ParsedDocument,
    index: &KeyIndex,
    collection_kg: Option<&CollectionKgFacts>,
    report: &mut BuildReport,
) -> rusqlite::Result<()> {
    let key = key_of(&doc.rel_path);
    let (key_text, key_error) = match &key {
        Ok(key) => (Some(key.as_str()), None),
        Err(e) => (None, Some(e.to_string())),
    };
    let owner_key = key
        .as_ref()
        .ok()
        .and_then(|key| index.owner(key))
        .map(|owner| owner.as_str());
    let meta = &parsed.metadata;
    conn.prepare_cached(
        "INSERT INTO document (rel_path, \"key\", key_error, kind, status, title, owners, tags, \
         topic, time_scope, confidence, sha256, owner_key, parse_note) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
    )?
    .execute(params![
        doc.rel_path,
        key_text,
        key_error,
        meta.kind,
        meta.status,
        meta.title,
        json_array(&meta.owners),
        json_array(&meta.tags),
        meta.topic,
        meta.time_scope,
        meta.confidence,
        doc.sha256,
        owner_key,
        parsed.parse_note,
    ])?;
    report.documents += 1;

    for entry in &parsed.entries {
        conn.prepare_cached(
            "INSERT INTO entry (rel_path, token, level, heading_line, end_line) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?
        .execute(params![
            doc.rel_path,
            entry.token,
            entry.level as i64,
            entry.heading_line,
            entry.end_line
        ])?;
        report.entries += 1;
    }

    for event in &parsed.events {
        conn.prepare_cached(
            "INSERT INTO event (rel_path, heading_line, end_line, event_id, kind, created_at_ms, \
             author, anchor_commit, head_commit, parent, resolves, source_json, mutates, \
             payload_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        )?
        .execute(params![
            doc.rel_path,
            event.heading_line,
            event.end_line,
            event.event_id,
            event.kind,
            event.created_at_ms,
            event.author,
            event.anchor_commit,
            event.head_commit,
            event.parent,
            event.resolves,
            event.source_json,
            json_array(&event.mutates),
            event.payload_json,
        ])?;
    }

    if let EntryDoc::Parsed(row) = &parsed.entry_doc {
        conn.prepare_cached(
            "INSERT INTO entry_doc (rel_path, entry_kind, status_since, created, closed, \
             revisit_by, valid, fields_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?
        .execute(params![
            doc.rel_path,
            row.entry_kind,
            row.status_since,
            row.created,
            row.closed,
            row.revisit_by,
            row.valid,
            row.fields_json,
        ])?;
    }

    let empty_custom = BTreeSet::new();
    let custom_relations = collection_kg
        .map(|kg| &kg.custom_relations)
        .unwrap_or(&empty_custom);

    for (ord, citation) in parsed.citations.iter().enumerate() {
        let resolution = index.resolve(&doc.rel_path, &citation.reference);
        let Some(kind) = edge_kind(&resolution) else {
            continue;
        };
        let (target_repo, target_key, target_token) = edge_target(&citation.reference);
        // Only a `File` or `Entry` citation on a recognized ontology / collection-declared relation
        // paragraph classifies as `body_rel`; unrecognized bold prose headers (`**Root cause:**`,
        // `**Fix wanted:**`, `**Cites:**`, `**Mutates:**`) de-contaminate to `prose_cite`.
        let raw_rel = match citation.reference {
            Reference::File { .. } | Reference::Entry { .. } => {
                parsed.relation_rels.get(&citation.line)
            }
            Reference::Bare { .. } | Reference::Malformed { .. } => None,
        };
        let (origin, rel, canonical_rel, direction) = match raw_rel
            .and_then(|r| classify_relation_label(r, custom_relations).map(|res| (r, res)))
        {
            Some((raw, resolved)) => (
                EdgeOrigin::BodyRel.as_str(),
                Some(raw.as_str()),
                Some(resolved.canonical_rel),
                Some(resolved.direction.as_str()),
            ),
            None => (EdgeOrigin::ProseCite.as_str(), None, None, None),
        };
        conn.prepare_cached(
            "INSERT INTO edge (src_rel_path, ord, line, kind, target_repo, target_key, \
             target_token, dst_key, rel, origin, canonical_rel, direction) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        )?
        .execute(params![
            doc.rel_path,
            ord as i64,
            citation.line,
            kind,
            target_repo,
            target_key,
            target_token,
            edge_dst_key(&resolution),
            rel,
            origin,
            canonical_rel,
            direction,
        ])?;
        report.edges += 1;
    }

    // Project frontmatter `type: ref` fields of box entries into `edge` with `origin = 'frontmatter_ref'`.
    if let (EntryDoc::Parsed(row), Some(kg)) = (&parsed.entry_doc, collection_kg) {
        if !kg.ref_fields.is_empty() {
            if let Ok(serde_json::Value::Object(fields_map)) =
                serde_json::from_str::<serde_json::Value>(&row.fields_json)
            {
                let mut next_ord = parsed.citations.len();
                for (field_name, &many) in &kg.ref_fields {
                    let Some(val) = fields_map.get(field_name) else {
                        continue;
                    };
                    let raw_targets: Vec<&str> = if many {
                        match val.as_array() {
                            Some(arr) => match arr
                                .iter()
                                .map(serde_json::Value::as_str)
                                .collect::<Option<Vec<_>>>()
                            {
                                Some(list) => list,
                                None => continue,
                            },
                            None => continue,
                        }
                    } else {
                        match val.as_str() {
                            Some(s) => vec![s],
                            None => continue,
                        }
                    };
                    for raw_target in raw_targets {
                        let bare = raw_target
                            .strip_prefix("[[")
                            .and_then(|rest| rest.strip_suffix("]]"))
                            .unwrap_or(raw_target);
                        let (kind, dst_key) = match Key::parse(bare) {
                            Ok(target_key) => {
                                let reference = Reference::File {
                                    repo: None,
                                    key: target_key,
                                };
                                let resolution = index.resolve(&doc.rel_path, &reference);
                                let Some(k) = edge_kind(&resolution) else {
                                    continue;
                                };
                                (k, edge_dst_key(&resolution).map(str::to_owned))
                            }
                            Err(_) => ("malformed", None),
                        };
                        conn.prepare_cached(
                            "INSERT INTO edge (src_rel_path, ord, line, kind, target_repo, target_key, \
                             target_token, dst_key, rel, origin, canonical_rel, direction) \
                             VALUES (?1, ?2, 0, ?3, NULL, ?4, NULL, ?5, ?6, ?7, ?8, 'forward')",
                        )?
                        .execute(params![
                            doc.rel_path,
                            next_ord as i64,
                            kind,
                            bare,
                            dst_key,
                            field_name.as_str(),
                            EdgeOrigin::FrontmatterRef.as_str(),
                            field_name.as_str(),
                        ])?;
                        next_ord += 1;
                        report.edges += 1;
                    }
                }
            }
        }
    }

    for (ord, anchor) in parsed.anchors.iter().enumerate() {
        conn.prepare_cached(
            "INSERT INTO anchor (src_rel_path, ord, target_path, target_fragment, kind, \
             anchor_scope, recorded_sha256) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?
        .execute(params![
            doc.rel_path,
            ord as i64,
            anchor.target_path,
            anchor.target_fragment,
            anchor.kind,
            anchor.anchor_scope,
            anchor.recorded_sha256,
        ])?;
    }

    for chunk in &parsed.chunks {
        conn.prepare_cached(
            "INSERT INTO chunk (chunk_id, rel_path, chunk_ix, start_line, end_line, entry_token, \
             entry_part, entry_parts, content, content_hash) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )?
        .execute(params![
            chunk.chunk_id,
            doc.rel_path,
            chunk.chunk_ix as i64,
            chunk.start_line as i64,
            chunk.end_line as i64,
            chunk.entry_token,
            chunk.entry_part.map(|n| n as i64),
            chunk.entry_parts.map(|n| n as i64),
            chunk.content,
            chunk.content_hash
        ])?;
        report.chunks += 1;
    }
    Ok(())
}

/// The `edge.kind` of a resolution; `None` for a bare token that names nothing in its own
/// document (not a citation, so no edge). Exhaustive, so a new resolution cannot go unstored.
pub(super) fn edge_kind(resolution: &Resolution) -> Option<&'static str> {
    Some(match resolution {
        Resolution::File { .. } => "file",
        Resolution::Entry { .. } => "entry",
        Resolution::Local { .. } => "local",
        Resolution::NotLocal => return None,
        Resolution::UnknownKey { .. } => "unknown_key",
        Resolution::KeyCollision { .. } => "key_collision",
        Resolution::UndefinedToken { .. } => "undefined_token",
        Resolution::AmbiguousToken { .. } => "ambiguous_token",
        Resolution::CrossRepo { .. } => "cross_repo",
        Resolution::Malformed { .. } => "malformed",
    })
}
/// The key of the document a citation resolved to: `file` and `entry` have one. For an entry
/// cited through a folder index it is the owned document that defines the token. Exhaustive, so
/// a new resolution has to say whether it names a document.
pub(super) fn edge_dst_key(resolution: &Resolution) -> Option<&str> {
    match resolution {
        Resolution::File { dst } | Resolution::Entry { dst, .. } => Some(dst.as_str()),
        Resolution::Local { .. }
        | Resolution::NotLocal
        | Resolution::UnknownKey { .. }
        | Resolution::KeyCollision { .. }
        | Resolution::UndefinedToken { .. }
        | Resolution::AmbiguousToken { .. }
        | Resolution::CrossRepo { .. }
        | Resolution::Malformed { .. } => None,
    }
}

/// `(target_repo, target_key, target_token)` of a citation, as written. A malformed target's raw
/// text goes in `target_key`.
fn edge_target(reference: &Reference) -> (Option<&str>, Option<&str>, Option<&str>) {
    match reference {
        Reference::File { repo, key } => (
            repo.as_ref().map(RepoName::as_str),
            Some(key.as_str()),
            None,
        ),
        Reference::Entry { repo, key, token } => (
            repo.as_ref().map(RepoName::as_str),
            Some(key.as_str()),
            Some(token.as_str()),
        ),
        Reference::Bare { token } => (None, None, Some(token.as_str())),
        Reference::Malformed { raw } => (None, Some(raw.as_str()), None),
    }
}

/// The `File` or `Entry` citation a stored edge was written from: the inverse of [`edge_target`]
/// on those two (`target_token` NULL is `File`). A stored `target_repo` reads back as written, so
/// a citation qualified with this repository's own name resolves as the unqualified one does. A
/// `Bare` or `Malformed` citation is never read back: its edge does not depend on the key index.
/// A row that does not read back (no key, a key or repo name outside the grammar) is an error:
/// this module wrote it.
pub(super) fn reference_of_edge(
    target_repo: Option<&str>,
    target_key: Option<&str>,
    target_token: Option<&str>,
) -> anyhow::Result<Reference> {
    let repo = target_repo
        .map(RepoName::parse)
        .transpose()
        .context("the stored target_repo of an edge")?;
    let key = Key::parse(target_key.context("a stored edge of a cited key has no target_key")?)
        .context("the stored target_key of an edge")?;
    Ok(match target_token {
        None => Reference::File { repo, key },
        Some(token) => Reference::Entry {
            repo,
            key,
            token: token.to_owned(),
        },
    })
}

/// `(kind, key, rel_paths, origin)` of a `problem` row, before it is stored. `origin` is the
/// `rel_path` of the document that alone decides the problem, and `None` for a problem of the key
/// index (which every document's path and text can change).
type ProblemRow = (&'static str, Option<String>, Vec<String>, Option<String>);

/// The `problem` row of an index problem: no origin.
pub(super) fn problem_row(problem: &IndexProblem) -> ProblemRow {
    match problem {
        IndexProblem::InvalidKey(KeyError::NotMarkdown(rel_path)) => {
            ("invalid_key", None, vec![rel_path.clone()], None)
        }
        IndexProblem::InvalidKey(
            KeyError::NonCanonical { rel_path, key } | KeyError::HexShaped { rel_path, key },
        ) => (
            "invalid_key",
            Some(key.clone()),
            vec![rel_path.clone()],
            None,
        ),
        IndexProblem::DuplicateKey { key, rel_paths } => (
            "duplicate_key",
            Some(key.as_str().to_owned()),
            rel_paths.clone(),
            None,
        ),
    }
}

/// Store one `problem` row and count it: every stored row is counted, whatever decided it.
pub(super) fn insert_problem(
    conn: &Connection,
    report: &mut BuildReport,
    (kind, key, rel_paths, origin): ProblemRow,
) -> rusqlite::Result<()> {
    conn.prepare_cached(
        "INSERT INTO problem (kind, \"key\", rel_paths, origin) VALUES (?1, ?2, ?3, ?4)",
    )?
    .execute(params![kind, key, json_array(&rel_paths), origin])?;
    report.problems += 1;
    Ok(())
}

/// The problem row of an entry document that does not read as an entry (`entry_unparsed`): its
/// key (NULL when the path has none), its path, and the document as its origin.
fn entry_problem(doc: &Document, parsed: &ParsedDocument) -> Option<ProblemRow> {
    (parsed.entry_doc == EntryDoc::Unparsed).then(|| {
        (
            "entry_unparsed",
            problem_key(doc),
            vec![doc.rel_path.clone()],
            Some(doc.rel_path.clone()),
        )
    })
}

/// The `key` of a problem row about a document: its key, NULL when its path has none.
fn problem_key(doc: &Document) -> Option<String> {
    key_of(&doc.rel_path).ok().map(|k| k.as_str().to_owned())
}

/// An `augmentation` row before it is stored: the document it belongs to, the path of the sidecar
/// that was read (`None` for a bare `true` declaration), and the shape that sidecar held.
struct AugmentationRow {
    rel_path: String,
    sidecar: Option<(String, AugmentationSidecar)>,
}

/// The `augmentation` row of a document, and the problem row when its declaration cannot give one
/// (E2-R9). The sidecar is read from `commit`'s tree and from nowhere else.
///
/// - `Declared { sidecar: None }` is a row with the path alone.
/// - A declared path is first judged by [`refuse_lexical_escape`], the rule the live reader
///   applies: an absolute path or a `..` segment is `sidecar_invalid`, and nothing is read. (Its
///   problem row names the path as declared: no path was looked up.)
/// - Otherwise the path read is the declared one's `Normal` components joined with `/`, as the
///   file system treats `docs/./a.yaml` (a tree lookup has no `.` entry). That path, not the
///   declared spelling, goes in the row and in the problem rows. A path the commit does not hold is
///   `sidecar_missing`; a link, a file that is not UTF-8 and a YAML error are `sidecar_invalid`.
/// - `Unparseable` is `augmentation_unparseable`, naming the document alone.
fn read_augmentation(
    repo: &git2::Repository,
    commit: &git2::Commit,
    doc: &Document,
    decl: &AugmentationDecl,
    problems: &mut Vec<ProblemRow>,
) -> Option<AugmentationRow> {
    let mut problem = |kind: &'static str, sidecar: Option<String>| {
        let mut rel_paths = vec![doc.rel_path.clone()];
        rel_paths.extend(sidecar);
        problems.push((
            kind,
            problem_key(doc),
            rel_paths,
            Some(doc.rel_path.clone()),
        ));
    };
    let declared = match decl {
        AugmentationDecl::None => return None,
        AugmentationDecl::Unparseable => {
            problem("augmentation_unparseable", None);
            return None;
        }
        AugmentationDecl::Declared { sidecar: None } => {
            return Some(AugmentationRow {
                rel_path: doc.rel_path.clone(),
                sidecar: None,
            })
        }
        AugmentationDecl::Declared {
            sidecar: Some(declared),
        } => declared,
    };
    if refuse_lexical_escape(declared, "read").is_err() {
        problem("sidecar_invalid", Some(declared.clone()));
        return None;
    }
    let read_path = Path::new(declared)
        .components()
        .filter_map(|c| match c {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/");
    let shape = match blob_text(repo, commit, &read_path) {
        Ok(Some(text)) => serde_yml::from_str::<AugmentationSidecar>(&text).ok(),
        Ok(None) => {
            problem("sidecar_missing", Some(read_path));
            return None;
        }
        Err(_) => None,
    };
    let Some(shape) = shape else {
        problem("sidecar_invalid", Some(read_path));
        return None;
    };
    Some(AugmentationRow {
        rel_path: doc.rel_path.clone(),
        sidecar: Some((read_path, shape)),
    })
}

/// Insert one `augmentation` row. `params_schema` is the JSON text of the sidecar's mapping (key
/// order as written); `append_mode` is 0 or 1.
fn store_augmentation(conn: &Connection, row: &AugmentationRow) -> anyhow::Result<()> {
    let (path, shape) = match &row.sidecar {
        Some((path, shape)) => (Some(path.as_str()), Some(shape)),
        None => (None, None),
    };
    let params_schema = shape
        .and_then(|s| s.params_schema.as_ref())
        .map(serde_json::Value::to_string);
    conn.prepare_cached(
        "INSERT INTO augmentation (rel_path, sidecar_rel_path, schema_version, prompt, \
         entry_collection, params_schema, append_mode, history_cap) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?
    .execute(params![
        row.rel_path,
        path,
        shape.map(|s| i64::from(s.schema_version)),
        shape.map(|s| s.prompt.as_str()),
        shape.and_then(|s| s.entry_collection.as_deref()),
        params_schema,
        shape.map(|s| i64::from(s.append_mode)),
        shape.and_then(|s| s.history_cap),
    ])?;
    Ok(())
}

/// A compact JSON array of strings: `["a","b"]`.
pub(super) fn json_array(items: &[String]) -> String {
    serde_json::Value::from(items.to_vec()).to_string()
}

/// Return the text of the first H1 in a markdown body, or `None` if none is
/// found. Handles both ATX (`# Title`) and setext (`Title\n=====`) headings.
/// Text inside fenced code blocks is correctly ignored.
pub fn first_h1(body: &str) -> Option<String> {
    use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};
    let parser = Parser::new(body);
    let mut in_h1 = false;
    let mut title = String::new();
    for event in parser {
        match event {
            Event::Start(Tag::Heading {
                level: HeadingLevel::H1,
                ..
            }) => in_h1 = true,
            Event::End(TagEnd::Heading(HeadingLevel::H1)) => {
                if !title.trim().is_empty() {
                    return Some(title.trim().to_string());
                }
                in_h1 = false;
                title.clear();
            }
            Event::Text(t) if in_h1 => title.push_str(&t),
            Event::Code(t) if in_h1 => title.push_str(&t),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::derived::scan::open_commit;
    use crate::librarian::derived::schema::{
        dump_all, dump_tree, open as open_index, open_in_memory,
    };
    use crate::librarian::derived::testkit::{
        clone_repo, git, repo_with, repo_with_commit, repo_with_raw_tree, FILE, LINK,
    };
    use crate::librarian::text::event_text::{render_event_section, EventSource};
    use rusqlite::types::Value;
    use sha2::{Digest, Sha256};

    const NULL: Value = Value::Null;

    fn t(s: &str) -> Value {
        Value::Text(s.to_owned())
    }

    fn sha_hex(bytes: &[u8]) -> String {
        format!("{:x}", Sha256::digest(bytes))
    }

    #[test]
    fn first_h1_extracts_title() {
        assert_eq!(first_h1("# Hello\n\nbody text"), Some("Hello".to_string()));
    }

    #[test]
    fn first_h1_skips_blank_and_code_fences() {
        let body = "\n```\n# not a header\n```\n\n# Real\n\nbody";
        assert_eq!(first_h1(body), Some("Real".to_string()));
    }

    #[test]
    fn first_h1_none_when_missing() {
        assert_eq!(first_h1("## Only H2\n\nno h1 here"), None);
        assert_eq!(first_h1(""), None);
    }

    #[test]
    fn first_h1_extracts_setext_heading() {
        let body = "Setext Title\n===========\n\nbody";
        assert_eq!(first_h1(body), Some("Setext Title".into()));
    }

    #[test]
    fn first_h1_ignores_h1_inside_code_fence() {
        let body = "```\n# not a heading\n```\n\n# Real Heading\n";
        assert_eq!(first_h1(body), Some("Real Heading".into()));
    }

    // mutation: widen one field of `BuildInput` to `pub(crate)` or `pub`. The compile_fail doctest
    // is outside the crate, so it cannot see a widening that stays inside the crate; this text
    // check can. Every field must be private or `pub(super)`: the one way to make the input is
    // `BuildInput::from_commit`, which takes the rules and the key space from the commit.
    #[test]
    fn every_field_of_build_input_stays_inside_derived() {
        let source = include_str!("build.rs");
        let start = source
            .find("pub struct BuildInput<'a> {")
            .expect("the struct BuildInput is in build.rs");
        let body = &source[start..];
        let body = &body[body.find('{').unwrap() + 1..body.find("\n}").unwrap()];
        let fields: Vec<&str> = body
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("//") && !l.starts_with("#["))
            .collect();
        let names: Vec<&str> = fields
            .iter()
            .filter_map(|l| l.split(':').next()?.split_whitespace().last())
            .collect();
        // Non-vacuity: the scan found the fields, not an empty or a wrong span.
        assert!(
            names.contains(&"repo") && names.contains(&"space"),
            "the scan of BuildInput found these fields: {names:?}"
        );
        for field in fields {
            assert!(
                field.starts_with("pub(super) ") || !field.starts_with("pub"),
                "a field of BuildInput is visible outside `derived`: {field}"
            );
        }
    }

    /// A one-commit repo holding `files` (path, text).
    fn fixture(files: &[(&str, &str)]) -> (tempfile::TempDir, git2::Repository) {
        let dir = tempfile::tempdir().unwrap();
        let entries: Vec<(&str, u32, &[u8])> = files
            .iter()
            .map(|&(path, text)| (path, FILE, text.as_bytes()))
            .collect();
        let repo = repo_with(dir.path(), &entries);
        (dir, repo)
    }

    /// The path every test records as the checkout root: it is only written to `checkout.root`.
    const ROOT: &str = "/fixture/root";

    /// What a caller does: the commit's own rules and key space, then the build. Every config
    /// file is read from the commit, so a failure of any of the three comes out of here.
    fn build_commit(conn: &mut Connection, repo: &git2::Repository) -> anyhow::Result<BuildReport> {
        let commit = open_commit(repo, "HEAD")?;
        build_full(
            conn,
            &BuildInput::from_commit(repo, &commit, Path::new(ROOT))?,
        )
    }

    fn count(conn: &Connection, table: &str) -> usize {
        conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap() as usize
    }

    /// A report is what the tables hold: no row is stored that the report does not count.
    fn assert_report_matches_tables(conn: &Connection, report: &BuildReport) {
        assert_eq!(report.documents, count(conn, "document"), "documents");
        assert_eq!(report.entries, count(conn, "entry"), "entries");
        assert_eq!(report.edges, count(conn, "edge"), "edges");
        assert_eq!(report.chunks, count(conn, "chunk"), "chunks");
        assert_eq!(report.skipped, count(conn, "skipped"), "skipped");
        assert_eq!(report.problems, count(conn, "problem"), "problems");
    }

    /// A fresh in-memory index of the repo's HEAD.
    fn built(repo: &git2::Repository) -> (Connection, BuildReport) {
        let mut conn = open_in_memory().unwrap();
        let report = build_commit(&mut conn, repo).unwrap();
        assert_report_matches_tables(&conn, &report);
        (conn, report)
    }

    /// The inputs digest of `commit` of `repo`, as the production parser would store it.
    fn digest_at(repo: &git2::Repository, commit: git2::Oid, parser_version: &str) -> String {
        let commit = repo.find_commit(commit).unwrap();
        BuildInput::from_commit(repo, &commit, Path::new(ROOT))
            .unwrap()
            .inputs_digest(parser_version)
            .unwrap()
    }

    // mutation: leave one input out of the digest (the rules, the key space, the repo name, its
    // source or the parser version), or fold a document's text into it.
    #[test]
    fn the_inputs_digest_follows_each_input() {
        use crate::librarian::derived::testkit::commit_files;
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        let doc: &[u8] = b"# A\n";
        let root = commit_files(&repo, &[("docs/a.md", doc)], &[], "root");
        let root_commit = repo.find_commit(root).unwrap();
        let child = |files: &[(&str, &[u8])]| commit_files(&repo, files, &[&root_commit], "child");
        let rules: &[u8] = b"[[rule]]\nglob = \"**/*.md\"\nkind = \"worktree\"\n";
        let rules_other: &[u8] = b"[[rule]]\nglob = \"**/*.md\"\nkind = \"another\"\n";
        let space: &[u8] = b"exclude = [\"contrib\"]\n";
        let space_commented: &[u8] = b"# the same rule\nexclude = [\"contrib\"]\n";
        let space_other: &[u8] = b"exclude = [\"docs\"]\n";
        let name: &[u8] = b"name = \"committed-name\"\n";
        let name_other: &[u8] = b"name = \"other-name\"\n";
        let config =
            |path: &'static str, bytes: &'static [u8]| child(&[("docs/a.md", doc), (path, bytes)]);
        let moved = [
            ("a rule file", config(".codescout/librarian.toml", rules)),
            (
                "another rule file",
                config(".codescout/librarian.toml", rules_other),
            ),
            ("a key space", config(".codescout/key-space.toml", space)),
            (
                "the same key space, commented",
                config(".codescout/key-space.toml", space_commented),
            ),
            (
                "another key space",
                config(".codescout/key-space.toml", space_other),
            ),
            (
                "a committed repo name",
                config(".codescout/repo.toml", name),
            ),
            (
                "another committed repo name",
                config(".codescout/repo.toml", name_other),
            ),
        ];
        let kept = [
            (
                "a document edited",
                child(&[("docs/a.md", b"# A, edited\n")]),
            ),
            (
                "a document added",
                child(&[("docs/a.md", doc), ("docs/b.md", b"# B\n")]),
            ),
        ];

        let base = digest_at(&repo, root, PARSER_VERSION);
        assert_eq!(
            base,
            digest_at(&repo, root, PARSER_VERSION),
            "a pure function"
        );
        assert_eq!(base.len(), 64, "{base}");
        assert!(
            base.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "lowercase hex: {base}"
        );
        for (what, id) in &kept {
            assert_eq!(
                base,
                digest_at(&repo, *id, PARSER_VERSION),
                "{what} keeps it"
            );
        }
        let mut seen = std::collections::BTreeSet::from([base.clone()]);
        for (what, id) in &moved {
            let digest = digest_at(&repo, *id, PARSER_VERSION);
            assert!(
                seen.insert(digest),
                "{what} gives a digest another input set gave"
            );
        }
        // The parser version is an input too.
        assert_ne!(base, digest_at(&repo, root, "another-parser-version"));
        assert_ne!(
            digest_at(&repo, moved[0].1, PARSER_VERSION),
            digest_at(&repo, moved[0].1, "another-parser-version")
        );
    }

    // The recipe of E4b1-R6, recomputed here field by field: a change of the order, a separator or
    // a spelling of an input is seen, not only a change of what the inputs are.
    #[test]
    fn the_inputs_digest_is_the_documented_recipe() {
        use crate::librarian::derived::schema::SCHEMA_VERSION;
        use crate::librarian::derived::testkit::commit_files;
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        let space = "exclude = [\"contrib\"]\n";
        let bare = commit_files(&repo, &[("a.md", b"# A\n")], &[], "bare");
        let full = commit_files(
            &repo,
            &[
                ("a.md", b"# A\n"),
                (".codescout/key-space.toml", space.as_bytes()),
                (".codescout/repo.toml", b"name = \"committed-name\"\n"),
            ],
            &[],
            "full",
        );
        let recipe = |id: git2::Oid, space: &str, name: &str, source: &str| {
            let commit = repo.find_commit(id).unwrap();
            let input = BuildInput::from_commit(&repo, &commit, Path::new(ROOT)).unwrap();
            let mut hasher = Sha256::new();
            for field in [
                SCHEMA_VERSION.to_string(),
                "the-parser".to_owned(),
                incremental::rules_hash(input.rules()),
                space.to_owned(),
                name.to_owned(),
                source.to_owned(),
            ] {
                hasher.update(field.as_bytes());
                hasher.update([0_u8]);
            }
            format!("{:x}", hasher.finalize())
        };
        assert_eq!(
            digest_at(&repo, bare, "the-parser"),
            recipe(bare, "absent", "repo", "unconfirmed")
        );
        assert_eq!(
            digest_at(&repo, full, "the-parser"),
            recipe(
                full,
                &format!("present:{space}"),
                "committed-name",
                "committed"
            )
        );
    }

    // mutation: store the digest of `PARSER_VERSION` whatever parser the build was given.
    #[test]
    fn every_build_stores_the_digest_of_the_parser_it_was_given() {
        let (_dir, repo) = fixture(&[("docs/a.md", "# A\n")]);
        let commit = open_commit(&repo, "HEAD").unwrap();
        let input = BuildInput::from_commit(&repo, &commit, Path::new(ROOT)).unwrap();
        let stored = |conn: &Connection| -> String {
            conn.query_row("SELECT inputs_digest FROM checkout", [], |r| r.get(0))
                .unwrap()
        };
        let mut conn = open_in_memory().unwrap();
        build_full(&mut conn, &input).unwrap();
        assert_eq!(stored(&conn), input.inputs_digest(PARSER_VERSION).unwrap());

        let other = Parser {
            version: "test-parser",
            parse: &parse_document,
        };
        rebuild(&mut conn, &input, &other, false, None).unwrap();
        assert_eq!(stored(&conn), input.inputs_digest("test-parser").unwrap());
        assert_ne!(stored(&conn), input.inputs_digest(PARSER_VERSION).unwrap());
    }

    #[test]
    fn a_markdown_file_below_files_or_hidden_of_a_box_takes_no_key_in_the_derived_index() {
        let (_dir, repo) = fixture(&[
            ("docs/x/k.md", "# K\n"),
            ("docs/boxes/b/b/files/k/readme.md", "# F\n"),
            ("docs/boxes/b/b/.hidden/k/notes.md", "# H\n"),
        ]);
        let (conn, _report) = built(&repo);
        let paths: Vec<String> = conn
            .prepare("SELECT rel_path FROM document ORDER BY rel_path")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(paths, ["docs/x/k.md"]);
        let dups: Vec<_> = problem_rows(&conn)
            .into_iter()
            .filter(|(kind, _, _)| kind == "duplicate_key")
            .collect();
        assert!(dups.is_empty(), "{dups:?}");
    }

    // mutation: an index problem gets an origin, or a document problem gets none, or the origin
    // is the sidecar's path (`rel_paths[1]`) and not the document's.
    #[test]
    fn every_problem_row_names_its_origin() {
        let unparsed = entry_text("entry_kind: finding\ntitle: X\n");
        let broken = declaring("ture");
        let missing = declaring("docs/augmentations/gone.yaml");
        let escaping = declaring("/docs/augmentations/t.yaml");
        let bad_sidecar = declaring("docs/augmentations/bad.yaml");
        let (_dir, repo) = fixture(&[
            ("docs/Bad_Name.md", "# Bad\n"),
            ("idx/same.md", "# S\n"),
            ("other/same.md", "# S\n"),
            ("docs/x.md", &unparsed),
            ("docs/missing.md", &missing),
            ("docs/escaping.md", &escaping),
            ("docs/broken.md", &broken),
            ("docs/badsidecar.md", &bad_sidecar),
            ("docs/augmentations/bad.yaml", "prompt: [\n"),
        ]);
        let (conn, report) = built(&repo);
        assert_eq!(report.problems, 7);
        let rows: Vec<(String, Option<String>, String)> = conn
            .prepare("SELECT kind, origin, rel_paths FROM problem ORDER BY kind, rel_paths")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let row = |kind: &str, origin: Option<&str>, rel_paths: &str| {
            (
                kind.to_owned(),
                origin.map(str::to_owned),
                rel_paths.to_owned(),
            )
        };
        assert_eq!(
            rows,
            [
                row(
                    "augmentation_unparseable",
                    Some("docs/broken.md"),
                    r#"["docs/broken.md"]"#
                ),
                row("duplicate_key", None, r#"["idx/same.md","other/same.md"]"#),
                row("entry_unparsed", Some("docs/x.md"), r#"["docs/x.md"]"#),
                row("invalid_key", None, r#"["docs/Bad_Name.md"]"#),
                row(
                    "sidecar_invalid",
                    Some("docs/badsidecar.md"),
                    r#"["docs/badsidecar.md","docs/augmentations/bad.yaml"]"#
                ),
                row(
                    "sidecar_invalid",
                    Some("docs/escaping.md"),
                    r#"["docs/escaping.md","/docs/augmentations/t.yaml"]"#
                ),
                row(
                    "sidecar_missing",
                    Some("docs/missing.md"),
                    r#"["docs/missing.md","docs/augmentations/gone.yaml"]"#
                ),
            ]
        );
    }

    // mutation: read a NULL `target_token` as an `Entry`, or drop the stored repo: a citation does
    // not read back as the one that was stored.
    #[test]
    fn a_stored_edge_target_reads_back_as_its_citation() {
        let key = Key::parse("a-doc-2").unwrap();
        let home = RepoName::parse("home").unwrap();
        let citations = [
            Reference::File {
                repo: None,
                key: key.clone(),
            },
            Reference::File {
                repo: Some(home.clone()),
                key: key.clone(),
            },
            Reference::Entry {
                repo: None,
                key: key.clone(),
                token: "T-1".to_owned(),
            },
            Reference::Entry {
                repo: Some(RepoName::parse("elsewhere").unwrap()),
                key,
                token: "FR-22".to_owned(),
            },
        ];
        for citation in citations {
            let (repo, key, token) = edge_target(&citation);
            assert_eq!(
                reference_of_edge(repo, key, token).unwrap(),
                citation,
                "{citation:?}"
            );
        }
        assert!(
            reference_of_edge(None, None, Some("T-1")).is_err(),
            "a bare token has no key"
        );
        assert!(reference_of_edge(None, Some("Not A Key"), None).is_err());
    }

    /// An event as a committed section, rendered by the writer.
    fn event_text(id: &str, kind: &str, mutates: &[&str], payload: serde_json::Value) -> EventText {
        EventText {
            id: id.to_owned(),
            kind: kind.to_owned(),
            created_at_ms: 1_794_637_800_000,
            author: Some("alice".to_owned()),
            anchor_commit: None,
            head_commit: None,
            parent: None,
            resolves: None,
            source: None,
            mutates: mutates.iter().map(|m| (*m).to_owned()).collect(),
            payload,
        }
    }

    fn section(e: &EventText) -> String {
        render_event_section(e)
    }

    /// `(event_id, kind, created_at_ms, mutates, payload_json, heading_line, end_line)` of every
    /// `event` row, by heading line.
    type EventCells = (String, String, i64, String, String, i64, i64);

    fn event_cells(conn: &Connection) -> Vec<EventCells> {
        conn.prepare(
            "SELECT event_id, kind, created_at_ms, mutates, payload_json, heading_line, end_line \
             FROM event ORDER BY heading_line",
        )
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    }

    // mutation: store `mutates.join(" ")` instead of the JSON array.
    #[test]
    fn event_sections_become_event_rows() {
        let note = event_text(
            "n-1",
            "note",
            &["[[b]]"],
            serde_json::json!({"text": "first\nsecond"}),
        );
        let verdict = event_text(
            "v-1",
            "verdict",
            &[],
            serde_json::json!({"outcome": "go", "score": 1.5}),
        );
        let doc = format!(
            "---\ntitle: Notes\n---\n# Notes\n\n## Events\n\n{}{}\n## Later\n\ntext\n",
            section(&note),
            section(&verdict)
        );
        let headings: Vec<i64> = doc
            .lines()
            .enumerate()
            .filter(|(_, l)| l.starts_with("### "))
            .map(|(i, _)| i as i64 + 1)
            .collect();
        let later = doc.lines().position(|l| l == "## Later").unwrap() as i64 + 1;
        let (_dir, repo) = fixture(&[("docs/notes.md", &doc)]);

        let (conn, _) = built(&repo);

        assert_eq!(
            event_cells(&conn),
            vec![
                (
                    "n-1".to_owned(),
                    "note".to_owned(),
                    1_794_637_800_000,
                    r#"["[[b]]"]"#.to_owned(),
                    r#"{"text":"first\nsecond"}"#.to_owned(),
                    headings[0],
                    headings[1] - 1
                ),
                (
                    "v-1".to_owned(),
                    "verdict".to_owned(),
                    1_794_637_800_000,
                    "[]".to_owned(),
                    r#"{"outcome":"go","score":1.5}"#.to_owned(),
                    headings[1],
                    later - 1
                ),
            ]
        );
    }

    /// The columns an event row may leave empty, and the source, round-trip through the build.
    #[test]
    fn an_events_optional_fields_and_source_are_stored() {
        let mut full = event_text("n-2", "note", &[], serde_json::json!({"text": "x"}));
        full.anchor_commit = Some("a1".to_owned());
        full.head_commit = Some("h2".to_owned());
        full.parent = Some("p3".to_owned());
        full.resolves = Some("r4".to_owned());
        full.source = Some(EventSource {
            kind: "url".to_owned(),
            uri: "https://example.invalid/x".to_owned(),
            payload: Some(serde_json::json!({"k": 1})),
        });
        let mut bare = event_text("n-3", "note", &[], serde_json::json!({"text": "y"}));
        bare.author = None;
        let doc = format!("# D\n\n## Events\n\n{}{}", section(&full), section(&bare));
        let (_dir, repo) = fixture(&[("docs/d.md", &doc)]);

        let (conn, _) = built(&repo);

        type Cells = Vec<Option<String>>;
        let cells: Vec<(String, Cells)> = conn
            .prepare(
                "SELECT event_id, author, anchor_commit, head_commit, parent, resolves, \
                 source_json FROM event ORDER BY heading_line",
            )
            .unwrap()
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    (1..7)
                        .map(|i| r.get::<_, Option<String>>(i))
                        .collect::<Result<Cells, _>>()?,
                ))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let s = |v: &str| Some(v.to_owned());
        assert_eq!(
            cells,
            vec![
                (
                    "n-2".to_owned(),
                    vec![
                        s("alice"),
                        s("a1"),
                        s("h2"),
                        s("p3"),
                        s("r4"),
                        s(r#"{"kind":"url","uri":"https://example.invalid/x","payload":{"k":1}}"#)
                    ]
                ),
                ("n-3".to_owned(), vec![None, None, None, None, None, None]),
            ]
        );
    }

    // mutation: key `event` on `(rel_path, event_id)`.
    #[test]
    fn one_id_twice_is_two_event_rows() {
        let one = event_text("same", "note", &[], serde_json::json!({"text": "one"}));
        let two = event_text("same", "note", &[], serde_json::json!({"text": "two"}));
        let doc = format!("# D\n\n## Events\n\n{}{}", section(&one), section(&two));
        let (_dir, repo) = fixture(&[("docs/d.md", &doc)]);

        let (conn, _) = built(&repo);

        let cells = event_cells(&conn);
        assert_eq!(cells.len(), 2, "{cells:?}");
        assert_eq!(cells[0].0, cells[1].0, "one id");
        assert_ne!(cells[0].5, cells[1].5, "two heading lines");
        assert_ne!(cells[0].4, cells[1].4, "two payloads");
    }

    // mutation: drop `event` from `DERIVED_TABLES`.
    #[test]
    fn a_rebuild_replaces_the_event_rows() {
        let e = event_text("n-1", "note", &[], serde_json::json!({"text": "gone soon"}));
        let with = format!("# D\n\n## Events\n\n{}", section(&e));
        let (_dir, repo) = fixture(&[("docs/d.md", &with)]);
        let (mut conn, _) = built(&repo);
        assert_eq!(count(&conn, "event"), 1);
        let parent = open_commit(&repo, "HEAD").unwrap();
        let second = crate::librarian::derived::testkit::commit_files(
            &repo,
            &[("docs/d.md", b"# D\n".as_slice())],
            &[&parent],
            "drop the event",
        );
        let commit = open_commit(&repo, &second.to_string()).unwrap();

        build_full(
            &mut conn,
            &BuildInput::from_commit(&repo, &commit, Path::new(ROOT)).unwrap(),
        )
        .unwrap();

        assert_eq!(count(&conn, "event"), 0, "a stale event row survived");
    }

    /// A document's whole row, in column order.
    fn doc_row(conn: &Connection, rel_path: &str) -> Vec<Value> {
        conn.query_row(
            "SELECT * FROM document WHERE rel_path = ?1",
            [rel_path],
            |r| {
                (0..r.as_ref().column_count())
                    .map(|i| r.get::<_, Value>(i))
                    .collect()
            },
        )
        .unwrap()
    }

    fn doc_cell(conn: &Connection, rel_path: &str, column: &str) -> Value {
        conn.query_row(
            &format!("SELECT \"{column}\" FROM document WHERE rel_path = ?1"),
            [rel_path],
            |r| r.get::<_, Value>(0),
        )
        .unwrap()
    }

    type EdgeRow = (
        i64,
        i64,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
    );

    /// `(ord, line, kind, target_repo, target_key, target_token)` of a document's edges, by `ord`.
    fn edges_of(conn: &Connection, src: &str) -> Vec<EdgeRow> {
        conn.prepare(
            "SELECT ord, line, kind, target_repo, target_key, target_token \
             FROM edge WHERE src_rel_path = ?1 ORDER BY ord",
        )
        .unwrap()
        .query_map([src], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    }

    fn edge(
        ord: i64,
        line: i64,
        kind: &str,
        repo: Option<&str>,
        key: Option<&str>,
        token: Option<&str>,
    ) -> EdgeRow {
        (
            ord,
            line,
            kind.to_owned(),
            repo.map(str::to_owned),
            key.map(str::to_owned),
            token.map(str::to_owned),
        )
    }

    fn skipped_rows(conn: &Connection) -> Vec<(String, String)> {
        conn.prepare("SELECT rel_path, reason FROM skipped ORDER BY rel_path, reason")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn problem_rows(conn: &Connection) -> Vec<(String, Option<String>, String)> {
        conn.prepare(
            "SELECT kind, \"key\", rel_paths FROM problem ORDER BY kind, \"key\", rel_paths",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    }

    /// `(chunk_id, rel_path, chunk_ix, content, content_hash)` of every chunk, by path and index.
    fn chunk_rows(conn: &Connection) -> Vec<(String, String, i64, String, String)> {
        conn.prepare(
            "SELECT chunk_id, rel_path, chunk_ix, content, content_hash \
             FROM chunk ORDER BY rel_path, chunk_ix",
        )
        .unwrap()
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    }

    /// A frontmatter `kind:` outranks the kind a rule gives the path, and says so in the
    /// confidence: `docs/superpowers/specs/*.md` is `spec` by built-in rule, a file that says
    /// `kind: plan` is a `plan`.
    // mutation: take the rule's kind before the frontmatter's in `derive_metadata`.
    #[test]
    fn a_frontmatter_kind_beats_a_built_in_rule() {
        let rules = default_rules().unwrap();
        let rel = "docs/superpowers/specs/x.md";
        // Anchor: without the frontmatter the built-in rule claims the path, so the assertion on
        // the frontmatter's kind cannot pass for want of a rule.
        let bare = derive_metadata(rel, None, "# X\n", &rules);
        assert_eq!((bare.kind.as_str(), bare.confidence), ("spec", 0.5));
        let text = "---\nkind: plan\n---\n# X\n\nbody\n";
        let (fm, body) = crate::markdown::frontmatter::parse(text).unwrap();
        let meta = derive_metadata(rel, fm.as_ref(), body, &rules);
        assert_eq!((meta.kind.as_str(), meta.confidence), ("plan", 1.0));
    }

    #[test]
    fn documents_get_keys_owner_and_metadata() {
        let bug_log = "---\nkind: tracker\nstatus: archived\ntitle: Bug log\n\
                       owners: [zed, amy]\ntags: [b, a]\ntopic: bugs\ntime_scope: rolling\n---\n\
                       # Not the title\n\nbody\n";
        let (_dir, repo) = fixture(&[
            (".codescout/repo.toml", "name = \"home\"\n"),
            (
                ".codescout/librarian.toml",
                "[[rule]]\nglob = \"docs/trackers/**/*.md\"\nkind = \"tracker\"\n\
                 status = \"active\"\ntags = [\"rule-tag\", \"b\"]\n",
            ),
            ("docs/trackers/README.md", "# Trackers\n"),
            ("docs/trackers/bug-log.md", bug_log),
            (
                "docs/research/2026-11-01-note.md",
                "# Research note\n\ntext\n",
            ),
            ("notes.md", "no heading here\n"),
        ]);
        let (conn, report) = built(&repo);
        assert_eq!(report.documents, 4);
        assert_eq!((report.skipped, report.problems), (0, 0));

        // Frontmatter wins over the committed rule (status), tags are the sorted union, the
        // owner is the nearest folder index.
        assert_eq!(
            doc_row(&conn, "docs/trackers/bug-log.md"),
            vec![
                t("docs/trackers/bug-log.md"),
                t("bug-log"),
                NULL,
                t("tracker"),
                t("archived"),
                t("Bug log"),
                t(r#"["amy","zed"]"#),
                t(r#"["a","b","rule-tag"]"#),
                t("bugs"),
                t("rolling"),
                Value::Real(1.0),
                t(&sha_hex(bug_log.as_bytes())),
                t("trackers"),
                NULL,
            ]
        );
        // No frontmatter: the committed rule gives kind, status and its tags; the title is the
        // first H1; confidence is 0.5; a folder index has no owner above it here.
        assert_eq!(
            doc_row(&conn, "docs/trackers/README.md"),
            vec![
                t("docs/trackers/README.md"),
                t("trackers"),
                NULL,
                t("tracker"),
                t("active"),
                t("Trackers"),
                t("[]"),
                t(r#"["b","rule-tag"]"#),
                NULL,
                NULL,
                Value::Real(0.5),
                t(&sha_hex(b"# Trackers\n")),
                NULL,
                NULL,
            ]
        );
        // A built-in default rule: kind and time scope from the rule, status `draft` because
        // the kind is known and the rule has none.
        assert_eq!(
            doc_row(&conn, "docs/research/2026-11-01-note.md"),
            vec![
                t("docs/research/2026-11-01-note.md"),
                t("2026-11-01-note"),
                NULL,
                t("memory"),
                t("draft"),
                t("Research note"),
                t("[]"),
                t("[]"),
                NULL,
                t("dated_snapshot"),
                Value::Real(0.5),
                t(&sha_hex(b"# Research note\n\ntext\n")),
                NULL,
                NULL,
            ]
        );
        // No rule, no frontmatter, no heading: `unknown` kind and status, no title.
        assert_eq!(
            doc_row(&conn, "notes.md"),
            vec![
                t("notes.md"),
                t("notes"),
                NULL,
                t("unknown"),
                t("unknown"),
                NULL,
                t("[]"),
                t("[]"),
                NULL,
                NULL,
                Value::Real(0.5),
                t(&sha_hex(b"no heading here\n")),
                NULL,
                NULL,
            ]
        );

        // The one checkout row: what was built, from which name, rules and commit.
        let commit_id = repo.head().unwrap().peel_to_commit().unwrap().id();
        let checkout: Vec<Value> = conn
            .query_row("SELECT * FROM checkout", [], |r| {
                (0..5).map(|i| r.get::<_, Value>(i)).collect()
            })
            .unwrap();
        assert_eq!(
            checkout,
            vec![
                t(ROOT),
                t("home"),
                t("committed"),
                t("committed+builtin"),
                t(&commit_id.to_string()),
            ]
        );
    }

    #[test]
    fn a_broken_frontmatter_file_is_indexed_with_a_parse_note() {
        // Review Focus 1: all three in ONE commit, and the build does not abort.
        let dir = tempfile::tempdir().unwrap();
        let broken = "---\nkind: [unterminated\n---\n# Real Title\n\nbody text\n";
        let repo = repo_with(
            dir.path(),
            &[
                ("docs/broken.md", FILE, broken.as_bytes()),
                ("docs/bad-bytes.md", FILE, &[0x66, 0xff, 0xfe]),
                ("docs/link.md", LINK, b"fine.md"),
                ("docs/fine.md", FILE, b"# Fine\n"),
            ],
        );
        let (conn, report) = built(&repo);

        assert_eq!(report.documents, 2, "the broken file and the fine one");
        assert_eq!(report.skipped, 2);
        assert_eq!(
            skipped_rows(&conn),
            [
                ("docs/bad-bytes.md".to_owned(), "not_utf8".to_owned()),
                ("docs/link.md".to_owned(), "symlink".to_owned()),
            ]
        );
        for skipped in ["docs/bad-bytes.md", "docs/link.md"] {
            let rows: i64 = conn
                .query_row(
                    "SELECT count(*) FROM document WHERE rel_path = ?1",
                    [skipped],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(rows, 0, "{skipped} has no document row");
        }

        // No frontmatter was read: the kind in the broken block did not count, the title is the
        // first H1 of the whole text, and the note says why.
        assert_eq!(
            doc_cell(&conn, "docs/broken.md", "parse_note"),
            t("frontmatter_error")
        );
        assert_eq!(doc_cell(&conn, "docs/broken.md", "kind"), t("unknown"));
        assert_eq!(doc_cell(&conn, "docs/broken.md", "title"), t("Real Title"));
        assert_eq!(
            doc_cell(&conn, "docs/broken.md", "confidence"),
            Value::Real(0.5)
        );
        // The whole text is the body: the chunks start at line 1 and hold the broken block.
        let chunks: Vec<_> = chunk_rows(&conn)
            .into_iter()
            .filter(|c| c.1 == "docs/broken.md")
            .collect();
        assert!(!chunks.is_empty());
        assert!(
            chunks[0].3.contains("kind: [unterminated"),
            "{:?}",
            chunks[0].3
        );
        let first_line: i64 = conn
            .query_row(
                "SELECT start_line FROM chunk WHERE rel_path = 'docs/broken.md' AND chunk_ix = 0",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(first_line, 1);
        // A healthy file carries no note.
        assert_eq!(doc_cell(&conn, "docs/fine.md", "parse_note"), NULL);
    }

    #[test]
    fn entries_are_the_headings_that_define_tokens() {
        let text = "---\nkind: tracker\n---\n# Log\n\n## F-1 — first\ntext one\n\n\
                    ### F-2 — nested\ntext two\n\n## Plain heading\ntext\n\n\
                    ```\n## X-9 — in a fence\n```\n\n## R-3 - third\nlast\n";
        let (_dir, repo) = fixture(&[("docs/log.md", text)]);
        let (conn, report) = built(&repo);
        let entries: Vec<(String, i64, i64, i64)> = conn
            .prepare(
                "SELECT token, level, heading_line, end_line FROM entry \
                 WHERE rel_path = 'docs/log.md' ORDER BY heading_line",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        // Lines are the file's own, frontmatter included; a section ends before the next
        // heading of its level or above; a heading in a fence defines nothing.
        assert_eq!(
            entries,
            [
                ("F-1".to_owned(), 2, 6, 11),
                ("F-2".to_owned(), 3, 9, 11),
                ("R-3".to_owned(), 2, 19, 20),
            ]
        );
        assert_eq!(report.entries, 3);
        // The chunk ranges are file lines too: the body starts below the 3-line frontmatter.
        let first_start: i64 = conn
            .query_row(
                "SELECT start_line FROM chunk WHERE chunk_ix = 0 AND rel_path = 'docs/log.md'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(first_start, 4);
    }

    #[test]
    fn citations_become_edges_with_their_resolution_kind() {
        let a = "# A\n\n## L-1 — local definition\n\nSee [[target]] and [[target:F-1]].\n\
                 Back to L-1 here.\nNobody defines Q-5.\nUnknown [[nokey]].\n\
                 Colliding [[same]].\nCross [[other-repo/target]].\n\
                 Malformed [[Bad Key!]].\nUndefined [[target:Z-9]].\n\
                 Ambiguous [[logs:F-1]].\n";
        let (_dir, repo) = fixture(&[
            (".codescout/repo.toml", "name = \"home\"\n"),
            ("docs/a.md", a),
            ("docs/target.md", "# Target\n\n## F-1 — the entry\n"),
            ("docs/dup/same.md", "# one\n"),
            ("docs/other/same.md", "# two\n"),
            ("logs/readme.md", "# Logs\n"),
            ("logs/x-log.md", "## F-1 — x\n"),
            ("logs/y-log.md", "## F-1 — y\n"),
        ]);
        let (conn, report) = built(&repo);
        assert_eq!(
            edges_of(&conn, "docs/a.md"),
            [
                edge(0, 5, "file", None, Some("target"), None),
                edge(1, 5, "entry", None, Some("target"), Some("F-1")),
                edge(2, 6, "local", None, None, Some("L-1")),
                // `ord` 3 is `Q-5`, a bare token no document defines: not stored, and the
                // later citations keep their own positions.
                edge(4, 8, "unknown_key", None, Some("nokey"), None),
                edge(5, 9, "key_collision", None, Some("same"), None),
                edge(
                    6,
                    10,
                    "cross_repo",
                    Some("other-repo"),
                    Some("target"),
                    None
                ),
                edge(7, 11, "malformed", None, Some("Bad Key!"), None),
                edge(8, 12, "undefined_token", None, Some("target"), Some("Z-9")),
                edge(9, 13, "ambiguous_token", None, Some("logs"), Some("F-1")),
            ]
        );
        assert_eq!(report.edges, 9);
        let not_local: i64 = conn
            .query_row(
                "SELECT count(*) FROM edge WHERE kind = 'not_local' OR target_token = 'Q-5'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(not_local, 0);
    }

    #[test]
    fn a_token_cited_twice_on_one_line_stores_two_edges() {
        let (_dir, repo) = fixture(&[
            (
                "a.md",
                "## T-1 — def\n\nsee T-1 and T-1 again [[b]] [[b]]\n",
            ),
            ("b.md", "# B\n"),
        ]);
        let (conn, _) = built(&repo);
        assert_eq!(
            edges_of(&conn, "a.md"),
            [
                edge(0, 3, "local", None, None, Some("T-1")),
                edge(1, 3, "local", None, None, Some("T-1")),
                edge(2, 3, "file", None, Some("b"), None),
                edge(3, 3, "file", None, Some("b"), None),
            ]
        );
    }

    /// `(kind, target_key, rel)` of a document's edges, by `ord`.
    type RelRow = (String, Option<String>, Option<String>);

    fn rel_rows(conn: &Connection, src: &str) -> Vec<RelRow> {
        conn.prepare("SELECT kind, target_key, rel FROM edge WHERE src_rel_path = ?1 ORDER BY ord")
            .unwrap()
            .query_map([src], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn rel_row(kind: &str, key: Option<&str>, rel: Option<&str>) -> RelRow {
        (
            kind.to_owned(),
            key.map(str::to_owned),
            rel.map(str::to_owned),
        )
    }

    // mutation: give every citation on a labelled line the rel (no `File`/`Entry` check).
    #[test]
    fn a_relation_paragraph_gives_its_citations_the_canonical_rel() {
        let a = "# A\n\n## F-1 — e\n\n**Depends on:** [[b]] [[b:B-1]] F-1 [[Bad Target]]\n[[c]]\n\nProse [[d]].\n";
        let (_dir, repo) = fixture(&[
            ("docs/a.md", a),
            ("docs/b.md", "# B\n\n## B-1 — x\n"),
            ("docs/c.md", "# C\n"),
            ("docs/d.md", "# D\n"),
        ]);

        let (conn, _) = built(&repo);

        assert_eq!(
            rel_rows(&conn, "docs/a.md"),
            [
                rel_row("file", Some("b"), Some("depends_on")),
                rel_row("entry", Some("b"), Some("depends_on")),
                rel_row("local", None, None),
                rel_row("malformed", Some("Bad Target"), None),
                rel_row("file", Some("c"), Some("depends_on")),
                rel_row("file", Some("d"), None),
            ]
        );
    }

    // A `**Cites:**` line written as the last line of an entry is a `prose_cite` (`cites`) edge whose
    // line lies inside that entry's section (E7a R4 + KG prose de-contamination).
    #[test]
    fn a_cites_line_at_the_end_of_an_entry_is_a_cites_edge_inside_its_span() {
        let a = "# A\n\n## R-1 \u{2014} one\n\nbody\n\n**Cites:** [[b]]\n\n## R-2 \u{2014} two\n\nbody\n";
        let (_dir, repo) = fixture(&[("docs/a.md", a), ("docs/b.md", "# B\n")]);

        let (conn, _) = built(&repo);

        assert_eq!(
            rel_rows(&conn, "docs/a.md"),
            [rel_row("file", Some("b"), None)]
        );
        let (edge_line, origin, coalesced): (u32, String, String) = conn
            .query_row(
                "SELECT line, origin, COALESCE(rel, 'cites') FROM edge WHERE src_rel_path = 'docs/a.md'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(origin, "prose_cite");
        assert_eq!(coalesced, "cites");
        let sections = crate::librarian::tools::link_scan::extract::entry_sections(a);
        let owner =
            crate::librarian::tools::link_scan::extract::entry_section_at(&sections, edge_line)
                .expect("the line lies in an entry");
        assert_eq!(owner.id, "R-1");
    }

    // mutation: skip the span filter (keep every line `relation_labels` names), or let unrecognized
    // prose labels (`**Mutates:**`) pollute KG `body_rel` edges.
    #[test]
    fn an_events_mutates_line_has_no_rel_and_a_relations_mutates_line_does() {
        let event = event_text("n-1", "note", &["[[b]]"], serde_json::json!({"text": "x"}));
        let doc = format!(
            "# A\n\n## Relations\n\n**Depends on:** [[b]]\n\n**Mutates:** [[b]]\n\n## Events\n\n{}\n**Depends on:** [[b]]\n",
            section(&event)
        );
        let (_dir, repo) = fixture(&[("docs/a.md", &doc), ("docs/b.md", "# B\n")]);

        let (conn, _) = built(&repo);

        assert_eq!(
            rel_rows(&conn, "docs/a.md"),
            [
                rel_row("file", Some("b"), Some("depends_on")),
                rel_row("file", Some("b"), None),
                rel_row("file", Some("b"), None),
                rel_row("file", Some("b"), None),
            ]
        );
    }
    // An event section's span runs to its last line inclusive (`end_line`), the end of the file
    // included: a relation line there is the event's text and has no rel. The first relation line
    // after the span (under the next heading) has its rel.
    // mutation: the span filter's `heading_line..=end_line` to `heading_line..end_line`.
    #[test]
    fn a_relation_line_on_an_event_spans_last_line_has_no_rel_and_one_after_the_span_does() {
        let event = event_text("n-1", "note", &[], serde_json::json!({"text": "x"}));
        let at_eof = format!(
            "# A\n\n## Events\n\n{}\n**Depends on:** [[c]]\n",
            section(&event)
        );
        let before_heading = format!(
            "# E\n\n## Events\n\n{}\n**Depends on:** [[c]]\n## Relations\n\n**Depends on:** [[c]]\n",
            section(&event)
        );
        let (_dir, repo) = fixture(&[
            ("docs/a.md", &at_eof),
            ("docs/e.md", &before_heading),
            ("docs/c.md", "# C\n"),
        ]);

        let (conn, _) = built(&repo);

        // The fixture: in each document the in-span relation line is the span's last line.
        let span_end = |rel_path: &str| -> i64 {
            conn.query_row(
                "SELECT end_line FROM event WHERE rel_path = ?1",
                [rel_path],
                |r| r.get(0),
            )
            .unwrap()
        };
        let lines_of = |rel_path: &str| -> Vec<i64> {
            conn.prepare("SELECT line FROM edge WHERE src_rel_path = ?1 ORDER BY ord")
                .unwrap()
                .query_map([rel_path], |r| r.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        let at_eof_lines = lines_of("docs/a.md");
        assert_eq!(at_eof_lines, [at_eof.lines().count() as i64]);
        assert_eq!(span_end("docs/a.md"), at_eof_lines[0]);
        let e_lines = lines_of("docs/e.md");
        assert_eq!(e_lines.len(), 2, "{e_lines:?}");
        assert_eq!(span_end("docs/e.md"), e_lines[0]);
        assert_eq!(
            e_lines[1],
            e_lines[0] + 3,
            "heading, blank line, relation line"
        );

        assert_eq!(
            rel_rows(&conn, "docs/a.md"),
            [rel_row("file", Some("c"), None)]
        );
        assert_eq!(
            rel_rows(&conn, "docs/e.md"),
            [
                rel_row("file", Some("c"), None),
                rel_row("file", Some("c"), Some("depends_on")),
            ]
        );
    }

    /// `(rel_path, entry_kind, status_since, created, closed, revisit_by, valid, fields_json)` of
    /// every `entry_doc` row, by path.
    type EntryDocCells = (
        String,
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
    );

    fn entry_doc_rows(conn: &Connection) -> Vec<EntryDocCells> {
        conn.prepare(
            "SELECT rel_path, entry_kind, status_since, created, closed, revisit_by, valid, \
             fields_json FROM entry_doc ORDER BY rel_path",
        )
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    }

    /// An entry document's text: the frontmatter lines between the fences, then a title.
    fn entry_text(frontmatter: &str) -> String {
        format!("---\n{frontmatter}---\n# X\n")
    }

    // mutation: `fields_json` from the whole `extra` (the reserved keys are not left out).
    #[test]
    fn an_entry_document_stores_its_entry_fields() {
        let text = entry_text(
            "entry_kind: finding\ntitle: X\nstatus: open\nstatus_since: 2026-11-01\n\
             created: 2026-10-30\nrevisit_by: 2026-12-01\nvalid: dated 2026-11-01\n\
             severity: high\ntags: [a]\n",
        );
        let (_dir, repo) = fixture(&[("docs/x.md", &text)]);

        let (conn, report) = built(&repo);

        assert_eq!(
            entry_doc_rows(&conn),
            [(
                "docs/x.md".to_owned(),
                "finding".to_owned(),
                "2026-11-01".to_owned(),
                "2026-10-30".to_owned(),
                None,
                Some("2026-12-01".to_owned()),
                Some("dated 2026-11-01".to_owned()),
                r#"{"severity":"high"}"#.to_owned(),
            )]
        );
        assert_eq!(report.problems, 0);
    }

    // mutation: render a `Validity` by its `Debug` form, or drop the condition of `conditional`.
    #[test]
    fn valid_is_stored_as_the_text_of_its_class_and_closed_as_a_date() {
        let base = "entry_kind: finding\ntitle: X\nstatus: done\nstatus_since: 2026-11-01\n\
                    created: 2026-10-30\n";
        let invariant = entry_text(&format!("{base}closed: 2026-11-02\nvalid: invariant\n"));
        let conditional = entry_text(&format!("{base}valid: conditional — the plan edit lands\n"));
        let none = entry_text(base);
        let (_dir, repo) = fixture(&[
            ("docs/a.md", &invariant),
            ("docs/b.md", &conditional),
            ("docs/c.md", &none),
        ]);

        let (conn, _) = built(&repo);

        let got: Vec<(String, Option<String>, Option<String>)> = entry_doc_rows(&conn)
            .into_iter()
            .map(|r| (r.0, r.4, r.6))
            .collect();
        assert_eq!(
            got,
            [
                (
                    "docs/a.md".to_owned(),
                    Some("2026-11-02".to_owned()),
                    Some("invariant".to_owned())
                ),
                (
                    "docs/b.md".to_owned(),
                    None,
                    Some("conditional — the plan edit lands".to_owned())
                ),
                ("docs/c.md".to_owned(), None, None),
            ]
        );
    }

    // mutation: store a row with an empty `created` (the date of a failed parse defaulted).
    #[test]
    fn an_entry_document_that_does_not_parse_is_a_problem_and_no_row() {
        let text =
            entry_text("entry_kind: finding\ntitle: X\nstatus: open\nstatus_since: 2026-11-01\n");
        let (_dir, repo) = fixture(&[("docs/x.md", &text)]);

        let (conn, report) = built(&repo);

        assert_eq!(count(&conn, "entry_doc"), 0, "{:?}", entry_doc_rows(&conn));
        assert_eq!(
            problem_rows(&conn),
            [(
                "entry_unparsed".to_owned(),
                Some("x".to_owned()),
                r#"["docs/x.md"]"#.to_owned()
            )]
        );
        assert_eq!(report.problems, 1);
    }
    // An `entry_kind` that is present and not null makes an entry document, whatever its type; a
    // value that is no string does not parse as one.
    // mutation: detect an entry document with `as_str` only (`5` and `[a]` are then no entry
    // document, and no problem row is written).
    #[test]
    fn a_non_string_entry_kind_is_an_unparsed_entry_document() {
        let rest = "title: X\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-10-30\n";
        let number = entry_text(&format!("entry_kind: 5\n{rest}"));
        let list = entry_text(&format!("entry_kind: [a]\n{rest}"));
        let (_dir, repo) = fixture(&[("docs/n.md", &number), ("docs/l.md", &list)]);

        let (conn, report) = built(&repo);

        assert_eq!(count(&conn, "entry_doc"), 0, "{:?}", entry_doc_rows(&conn));
        assert_eq!(
            problem_rows(&conn),
            [
                (
                    "entry_unparsed".to_owned(),
                    Some("l".to_owned()),
                    r#"["docs/l.md"]"#.to_owned()
                ),
                (
                    "entry_unparsed".to_owned(),
                    Some("n".to_owned()),
                    r#"["docs/n.md"]"#.to_owned()
                ),
            ]
        );
        assert_eq!(report.problems, 2);
    }

    // mutation: the key of the problem row is the file stem, or the row is left out for a path
    // that has no key.
    #[test]
    fn an_unparsed_entry_document_at_a_path_with_no_key_has_a_null_key() {
        let text = entry_text("entry_kind: finding\ntitle: X\n");
        let (_dir, repo) = fixture(&[("docs/Bad_Name.md", &text)]);

        let (conn, report) = built(&repo);

        assert_eq!(
            problem_rows(&conn),
            [
                (
                    "entry_unparsed".to_owned(),
                    None,
                    r#"["docs/Bad_Name.md"]"#.to_owned()
                ),
                (
                    "invalid_key".to_owned(),
                    Some("bad_name".to_owned()),
                    r#"["docs/Bad_Name.md"]"#.to_owned()
                ),
            ]
        );
        assert_eq!(report.problems, 2);
    }

    // mutation: detect an entry document by `status` instead of `entry_kind`.
    #[test]
    fn a_ledger_is_not_an_entry_document() {
        let ledger = "---\nkind: tracker\nstatus: active\ntitle: L\n---\n# L\n\n## F-1 — x\n";
        let (_dir, repo) = fixture(&[("docs/l.md", ledger)]);

        let (conn, report) = built(&repo);

        assert_eq!(count(&conn, "entry_doc"), 0);
        assert_eq!(problem_rows(&conn), []);
        assert_eq!(report.problems, 0);
    }

    // mutation: test for the key (`contains_key`) and not for a value that is not null; or read
    // an entry document out of a frontmatter block that does not parse.
    #[test]
    fn a_null_entry_kind_or_a_broken_frontmatter_is_not_an_entry_document() {
        let null_kind = entry_text("entry_kind:\ntitle: X\nstatus: open\n");
        let broken = "---\nentry_kind: [unterminated\n---\n# Broken\n";
        let (_dir, repo) = fixture(&[("docs/n.md", &null_kind), ("docs/b.md", broken)]);

        let (conn, report) = built(&repo);

        assert_eq!(count(&conn, "entry_doc"), 0);
        assert_eq!(problem_rows(&conn), []);
        assert_eq!(report.problems, 0);
    }

    // mutation: drop `entry_doc` from `DERIVED_TABLES`.
    #[test]
    fn a_rebuild_replaces_the_entry_doc_rows() {
        let text = entry_text(
            "entry_kind: finding\ntitle: X\nstatus: open\nstatus_since: 2026-11-01\n\
             created: 2026-10-30\n",
        );
        let (_dir, repo) = fixture(&[("docs/d.md", &text)]);
        let (mut conn, _) = built(&repo);
        assert_eq!(count(&conn, "entry_doc"), 1);
        let parent = open_commit(&repo, "HEAD").unwrap();
        let second = crate::librarian::derived::testkit::commit_files(
            &repo,
            &[("docs/d.md", b"# D\n".as_slice())],
            &[&parent],
            "no longer an entry",
        );
        let commit = open_commit(&repo, &second.to_string()).unwrap();

        build_full(
            &mut conn,
            &BuildInput::from_commit(&repo, &commit, Path::new(ROOT)).unwrap(),
        )
        .unwrap();

        assert_eq!(
            count(&conn, "entry_doc"),
            0,
            "a stale entry_doc row survived"
        );
    }

    // mutation: insert the document problems in scan order (no sort), or before the index's own
    // problem rows.
    #[test]
    fn document_problem_rows_follow_the_index_rows_sorted_by_kind_key_and_path() {
        let unparsed = entry_text("entry_kind: finding\n");
        let (_dir, repo) = fixture(&[
            ("docs/c.md", &unparsed),
            ("x/b.md", &unparsed),
            ("docs/Bad_Name.md", "# Bad\n"),
        ]);

        let (conn, report) = built(&repo);

        let in_order: Vec<(String, Option<String>)> = conn
            .prepare("SELECT kind, \"key\" FROM problem ORDER BY rowid")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            in_order,
            [
                ("invalid_key".to_owned(), Some("bad_name".to_owned())),
                ("entry_unparsed".to_owned(), Some("b".to_owned())),
                ("entry_unparsed".to_owned(), Some("c".to_owned())),
            ]
        );
        assert_eq!(report.problems, 3);
    }
    /// `(rel_path, sidecar_rel_path, schema_version, prompt, entry_collection, params_schema,
    /// append_mode, history_cap)` of every `augmentation` row, by path.
    type AugmentationCells = (
        String,
        Option<String>,
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<i64>,
        Option<i64>,
    );

    fn augmentation_rows(conn: &Connection) -> Vec<AugmentationCells> {
        conn.prepare(
            "SELECT rel_path, sidecar_rel_path, schema_version, prompt, entry_collection, \
             params_schema, append_mode, history_cap FROM augmentation \
             ORDER BY rel_path",
        )
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    }

    /// A tracker's text whose frontmatter carries `expects_augmentation: <decl>`.
    fn declaring(decl: &str) -> String {
        format!("---\nkind: tracker\nstatus: active\nexpects_augmentation: {decl}\n---\n# T\n")
    }

    // mutation: read the default name `rel_path_for` gives instead of the declared path, with the
    // sidecar committed under another name.
    #[test]
    fn a_declared_sidecar_gives_the_shape_row() {
        let sidecar = "prompt: P\nentry_collection: rows\nappend_mode: true\nhistory_cap: 3\n\
                       params_schema:\n  type: object\n  required: [a]\n";
        let (_dir, repo) = fixture(&[
            ("docs/t.md", &declaring("docs/augmentations/t.yaml")),
            ("docs/augmentations/t.yaml", sidecar),
        ]);

        let (conn, report) = built(&repo);

        assert_eq!(
            augmentation_rows(&conn),
            [(
                "docs/t.md".to_owned(),
                Some("docs/augmentations/t.yaml".to_owned()),
                Some(1),
                Some("P".to_owned()),
                Some("rows".to_owned()),
                Some(r#"{"type":"object","required":["a"]}"#.to_owned()),
                Some(1),
                Some(3),
            )]
        );
        assert_eq!(problem_rows(&conn), []);
        assert_eq!(report.problems, 0);
    }

    // mutation: an absent `append_mode` stored as NULL, or an absent `schema_version` as 0.
    #[test]
    fn a_sidecar_with_only_a_prompt_takes_the_sidecar_defaults() {
        let (_dir, repo) = fixture(&[
            ("docs/t.md", &declaring("docs/augmentations/t.yaml")),
            ("docs/augmentations/t.yaml", "prompt: only\n"),
        ]);

        let (conn, _) = built(&repo);

        assert_eq!(
            augmentation_rows(&conn),
            [(
                "docs/t.md".to_owned(),
                Some("docs/augmentations/t.yaml".to_owned()),
                Some(1),
                Some("only".to_owned()),
                None,
                None,
                Some(0),
                None,
            )]
        );
    }

    // mutation: map `Declared { sidecar: None }` to no row.
    #[test]
    fn a_true_declaration_is_augmented_without_a_shape() {
        let (_dir, repo) = fixture(&[
            ("docs/t.md", &declaring("true")),
            // The default name `rel_path_for` gives: a `true` declaration must not go looking.
            ("docs/augmentations/docs-t.yaml", "prompt: P\n"),
        ]);

        let (conn, report) = built(&repo);

        assert_eq!(
            augmentation_rows(&conn),
            [(
                "docs/t.md".to_owned(),
                None,
                None,
                None,
                None,
                None,
                None,
                None
            )]
        );
        assert_eq!(problem_rows(&conn), []);
        assert_eq!(report.problems, 0);
    }

    /// Every spelling YAML authors write for "yes" arms the declaration: a quoted `"true"`, `yes`,
    /// `on`, `1`, and the case-folded `True`. Each gives a shape-less augmentation row and no
    /// problem; a quoted `"true"` read as unparseable would drop the document from
    /// `find(augmented=true)`.
    // mutation: drop `"true" | "yes"` (or any other spelling) from `parse_declaration`'s string arm.
    #[test]
    fn every_truthy_spelling_arms_the_declaration() {
        for decl in ["\"true\"", "'true'", "yes", "on", "1", "True", "\"yes\""] {
            let (_dir, repo) = fixture(&[("docs/t.md", &declaring(decl))]);

            let (conn, report) = built(&repo);

            assert_eq!(
                augmentation_rows(&conn),
                [(
                    "docs/t.md".to_owned(),
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None
                )],
                "{decl}"
            );
            assert_eq!(problem_rows(&conn), [], "{decl}");
            assert_eq!(report.problems, 0, "{decl}");
        }
    }

    // mutation: drop the `refuse_lexical_escape` call (the absolute case then gives a row).
    #[test]
    fn a_bad_sidecar_is_a_problem_and_no_shape() {
        let good: &[u8] = b"prompt: P\n";
        type Case<'a> = (
            &'a str,
            &'a str,
            Vec<(&'a str, u32, &'a [u8])>,
            &'a str,
            &'a str,
        );
        let cases: Vec<Case> = vec![
            (
                "the file is not in the commit",
                "docs/augmentations/t.yaml",
                vec![],
                "sidecar_missing",
                r#"["docs/t.md","docs/augmentations/t.yaml"]"#,
            ),
            (
                "a `..` segment (the file it reaches is committed)",
                "../x.yaml",
                vec![("x.yaml", FILE, good)],
                "sidecar_invalid",
                r#"["docs/t.md","../x.yaml"]"#,
            ),
            (
                "an absolute path (that file is committed)",
                "/docs/augmentations/t.yaml",
                vec![("docs/augmentations/t.yaml", FILE, good)],
                "sidecar_invalid",
                r#"["docs/t.md","/docs/augmentations/t.yaml"]"#,
            ),
            (
                "the sidecar is a link in the commit",
                "docs/augmentations/t.yaml",
                vec![
                    ("docs/augmentations/t.yaml", LINK, b"real.yaml"),
                    ("docs/augmentations/real.yaml", FILE, good),
                ],
                "sidecar_invalid",
                r#"["docs/t.md","docs/augmentations/t.yaml"]"#,
            ),
            (
                "the sidecar's directory is a link in the commit",
                "docs/augmentations/t.yaml",
                vec![("docs/augmentations", LINK, b"../shared")],
                "sidecar_invalid",
                r#"["docs/t.md","docs/augmentations/t.yaml"]"#,
            ),
            (
                "the sidecar is not YAML",
                "docs/augmentations/t.yaml",
                vec![("docs/augmentations/t.yaml", FILE, b"prompt: [\n")],
                "sidecar_invalid",
                r#"["docs/t.md","docs/augmentations/t.yaml"]"#,
            ),
            (
                "the sidecar has no prompt",
                "docs/augmentations/t.yaml",
                vec![(
                    "docs/augmentations/t.yaml",
                    FILE,
                    b"entry_collection: rows\n",
                )],
                "sidecar_invalid",
                r#"["docs/t.md","docs/augmentations/t.yaml"]"#,
            ),
            (
                "the sidecar is not UTF-8",
                "docs/augmentations/t.yaml",
                vec![("docs/augmentations/t.yaml", FILE, &[0xff, 0xfe])],
                "sidecar_invalid",
                r#"["docs/t.md","docs/augmentations/t.yaml"]"#,
            ),
        ];
        for (name, decl, files, kind, rel_paths) in cases {
            let doc = declaring(decl);
            let mut entries: Vec<(&str, u32, &[u8])> = vec![("docs/t.md", FILE, doc.as_bytes())];
            entries.extend(files);
            let dir = tempfile::tempdir().unwrap();
            let repo = repo_with(dir.path(), &entries);

            let (conn, report) = built(&repo);

            assert_eq!(augmentation_rows(&conn), [], "{name}: no shape");
            assert_eq!(
                problem_rows(&conn),
                [(kind.to_owned(), Some("t".to_owned()), rel_paths.to_owned())],
                "{name}"
            );
            assert_eq!(report.problems, 1, "{name}");
            assert_eq!(count(&conn, "document"), 1, "{name}: the document stays");
        }
    }

    // mutation: pass the declared string to `blob_text` unchanged (a `.` component then names no
    // tree entry); or record the declared string in the row and in the problem.
    #[test]
    fn a_dot_component_reads_like_the_live_reader() {
        for decl in [
            "docs/./augmentations/t.yaml",
            "./docs/augmentations/t.yaml",
            "docs//augmentations/t.yaml",
        ] {
            let (_dir, repo) = fixture(&[
                ("docs/t.md", &declaring(decl)),
                ("docs/augmentations/t.yaml", "prompt: P\n"),
            ]);

            let (conn, _) = built(&repo);

            let rows = augmentation_rows(&conn);
            assert_eq!(rows.len(), 1, "{decl}: {rows:?}");
            assert_eq!(
                rows[0].1.as_deref(),
                Some("docs/augmentations/t.yaml"),
                "{decl}: the row holds the path that was read"
            );
            assert_eq!(problem_rows(&conn), [], "{decl}");
        }
        // A missing file is named by the path that was looked up, not the declared spelling.
        let (_dir, repo) = fixture(&[("docs/t.md", &declaring("docs/./augmentations/gone.yaml"))]);
        let (conn, _) = built(&repo);
        assert_eq!(
            problem_rows(&conn),
            [(
                "sidecar_missing".to_owned(),
                Some("t".to_owned()),
                r#"["docs/t.md","docs/augmentations/gone.yaml"]"#.to_owned()
            )]
        );
    }

    // mutation: treat `Unparseable` as `None`, or `false` as a declaration.
    #[test]
    fn an_unparseable_declaration_is_a_problem_and_a_false_one_is_nothing() {
        let broken = "---\nexpects_augmentation: [unterminated\n---\n# B\n".to_owned();
        let cases: Vec<(&str, String, bool)> = vec![
            ("a misspelt true", declaring("ture"), true),
            ("a key with no value", declaring(""), true),
            ("a mapping", declaring("{a: 1}"), true),
            ("false", declaring("false"), false),
            ("no", declaring("no"), false),
            ("0", declaring("0"), false),
            ("a frontmatter that does not parse", broken, false),
        ];
        for (name, doc, is_problem) in cases {
            let (_dir, repo) = fixture(&[("docs/t.md", &doc)]);

            let (conn, report) = built(&repo);

            assert_eq!(augmentation_rows(&conn), [], "{name}: no row");
            let expected: Vec<(String, Option<String>, String)> = if is_problem {
                vec![(
                    "augmentation_unparseable".to_owned(),
                    Some("t".to_owned()),
                    r#"["docs/t.md"]"#.to_owned(),
                )]
            } else {
                vec![]
            };
            assert_eq!(problem_rows(&conn), expected, "{name}");
            assert_eq!(report.problems, expected.len(), "{name}");
        }
    }

    // mutation: drop `augmentation` from `DERIVED_TABLES`.
    #[test]
    fn a_rebuild_replaces_the_augmentation_rows() {
        let (_dir, repo) = fixture(&[
            ("docs/t.md", &declaring("docs/augmentations/t.yaml")),
            ("docs/augmentations/t.yaml", "prompt: A\n"),
        ]);
        let (mut conn, _) = built(&repo);
        assert_eq!(count(&conn, "augmentation"), 1);
        let parent = open_commit(&repo, "HEAD").unwrap();
        let edited = crate::librarian::derived::testkit::commit_files(
            &repo,
            &[
                (
                    "docs/t.md",
                    declaring("docs/augmentations/t.yaml").as_bytes(),
                ),
                ("docs/augmentations/t.yaml", b"prompt: B\n".as_slice()),
            ],
            &[&parent],
            "edit the sidecar",
        );
        let commit = open_commit(&repo, &edited.to_string()).unwrap();
        build_full(
            &mut conn,
            &BuildInput::from_commit(&repo, &commit, Path::new(ROOT)).unwrap(),
        )
        .unwrap();
        let prompts: Vec<Option<String>> =
            augmentation_rows(&conn).into_iter().map(|r| r.3).collect();
        assert_eq!(prompts, [Some("B".to_owned())], "the old row survived");

        let parent = commit;
        let plain = crate::librarian::derived::testkit::commit_files(
            &repo,
            &[("docs/t.md", b"# T\n".as_slice())],
            &[&parent],
            "no longer augmented",
        );
        let commit = open_commit(&repo, &plain.to_string()).unwrap();
        build_full(
            &mut conn,
            &BuildInput::from_commit(&repo, &commit, Path::new(ROOT)).unwrap(),
        )
        .unwrap();

        assert_eq!(
            count(&conn, "augmentation"),
            0,
            "a stale augmentation row survived"
        );
    }

    #[test]
    fn chunk_ids_are_deterministic() {
        let long = format!(
            "# T\n\n{}\n\n## S2\n\n{}\n",
            "alpha ".repeat(300),
            "beta ".repeat(300)
        );
        let files = [
            ("docs/one.md", long.as_str()),
            ("docs/two.md", long.as_str()),
        ];
        let (_d1, repo1) = fixture(&files);
        let (_d2, repo2) = fixture(&files);
        let (conn1, _) = built(&repo1);
        let (conn2, _) = built(&repo2);
        let first = chunk_rows(&conn1);
        assert_eq!(
            first,
            chunk_rows(&conn2),
            "two builds, equal ids and content"
        );
        assert!(first.len() >= 4, "two documents, several chunks each");
        // The rule: sha256(rel_path "\n" chunk_ix "\n" content_hash), lower-case hex.
        for (id, path, ix, content, content_hash) in &first {
            assert_eq!(content_hash, &sha_hex(content.as_bytes()));
            let expected = sha_hex(format!("{path}\n{ix}\n{content_hash}").as_bytes());
            assert_eq!(id, &expected, "{path} chunk {ix}");
        }
        // Two documents with one text still have distinct ids: the path is part of the rule.
        let mut ids: Vec<&String> = first.iter().map(|c| &c.0).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), first.len());
    }

    #[test]
    fn an_invalid_key_is_stored_as_a_problem_and_the_document_row_keeps_key_error() {
        let (_dir, repo) = fixture(&[
            ("docs/Bad_Name.md", "# Bad\n\n## F-1 — still indexed\n"),
            ("docs/0123456789abcdef.md", "# Hex\n"),
            ("docs/fine.md", "# Fine\n"),
        ]);
        let (conn, report) = built(&repo);
        assert_eq!(
            report.documents, 3,
            "an invalid key does not drop the document"
        );
        assert_eq!(report.problems, 2);
        assert_eq!(doc_cell(&conn, "docs/Bad_Name.md", "key"), NULL);
        let Value::Text(message) = doc_cell(&conn, "docs/Bad_Name.md", "key_error") else {
            panic!("key_error is text");
        };
        assert!(
            message.contains("docs/Bad_Name.md") && message.contains("bad_name"),
            "{message}"
        );
        assert_eq!(doc_cell(&conn, "docs/0123456789abcdef.md", "key"), NULL);
        let Value::Text(message) = doc_cell(&conn, "docs/0123456789abcdef.md", "key_error") else {
            panic!("key_error is text");
        };
        assert!(message.contains("16 hex"), "{message}");
        assert_eq!(doc_cell(&conn, "docs/fine.md", "key_error"), NULL);
        // The rest of the document is still read: its entries and chunks exist.
        let entries: i64 = conn
            .query_row(
                "SELECT count(*) FROM entry WHERE rel_path = 'docs/Bad_Name.md'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(entries, 1);
        assert_eq!(
            problem_rows(&conn),
            [
                (
                    "invalid_key".to_owned(),
                    Some("0123456789abcdef".to_owned()),
                    r#"["docs/0123456789abcdef.md"]"#.to_owned()
                ),
                (
                    "invalid_key".to_owned(),
                    Some("bad_name".to_owned()),
                    r#"["docs/Bad_Name.md"]"#.to_owned()
                ),
            ]
        );
    }

    #[test]
    fn a_collision_excludes_both_from_the_key_maps_but_keeps_both_rows() {
        let (_dir, repo) = fixture(&[
            ("idx/readme.md", "# Idx\n"),
            (
                "idx/same.md",
                "## F-1 — in idx same\n\nF-1 is defined here.\n",
            ),
            ("other/same.md", "# Other\n"),
            ("cite.md", "[[same]] [[same:F-1]] [[idx:F-1]]\n"),
        ]);
        let (conn, report) = built(&repo);
        assert_eq!(
            report.documents, 4,
            "both colliding documents keep their rows"
        );
        for path in ["idx/same.md", "other/same.md"] {
            assert_eq!(doc_cell(&conn, path, "key"), t("same"), "{path}");
            assert_eq!(doc_cell(&conn, path, "key_error"), NULL, "{path}");
            // Left out of the owner map: a colliding document has no owner.
            assert_eq!(doc_cell(&conn, path, "owner_key"), NULL, "{path}");
        }
        assert_eq!(
            problem_rows(&conn),
            [(
                "duplicate_key".to_owned(),
                Some("same".to_owned()),
                r#"["idx/same.md","other/same.md"]"#.to_owned()
            )]
        );
        assert_eq!(
            edges_of(&conn, "cite.md"),
            [
                edge(0, 1, "key_collision", None, Some("same"), None),
                edge(1, 1, "key_collision", None, Some("same"), Some("F-1")),
                // `idx/same.md` defines F-1 under the owner `idx`, but it is excluded from the
                // owner's candidates, so nobody under `idx` defines it.
                edge(2, 1, "undefined_token", None, Some("idx"), Some("F-1")),
            ]
        );
        // Out of the key maps, yet in the path map: its own bare token still resolves locally.
        assert_eq!(
            edges_of(&conn, "idx/same.md"),
            [edge(0, 3, "local", None, None, Some("F-1"))]
        );
    }

    #[test]
    fn rebuilding_twice_dumps_identically() {
        let (_dir, repo) = fixture(&[
            (".codescout/repo.toml", "name = \"home\"\n"),
            (
                "docs/a.md",
                "# A\n\n## F-1 — def\n\nsee F-1 and [[b]] and [[nokey]]\n",
            ),
            ("docs/b.md", "# B\n"),
            ("docs/Bad_Name.md", "# Bad\n"),
        ]);
        let mut conn = open_in_memory().unwrap();
        build_commit(&mut conn, &repo).unwrap();
        let first = dump_all(&conn);
        // The dump is not vacuous: every derived table but `skipped` has rows.
        for table in ["checkout", "document", "entry", "edge", "chunk", "problem"] {
            assert!(!first[table].is_empty(), "{table} has rows");
        }
        // A second build into the same connection.
        build_commit(&mut conn, &repo).unwrap();
        assert_eq!(first, dump_all(&conn));
        // And a build into a fresh connection from a second clone of the content.
        let (_dir2, repo2) = fixture(&[
            (".codescout/repo.toml", "name = \"home\"\n"),
            (
                "docs/a.md",
                "# A\n\n## F-1 — def\n\nsee F-1 and [[b]] and [[nokey]]\n",
            ),
            ("docs/b.md", "# B\n"),
            ("docs/Bad_Name.md", "# Bad\n"),
        ]);
        let (fresh, _) = built(&repo2);
        assert_eq!(first, dump_all(&fresh));
    }

    #[test]
    fn a_second_build_leaves_exactly_one_checkout_row() {
        let (_dir, repo) = fixture(&[("a.md", "# A\n")]);
        let mut conn = open_in_memory().unwrap();
        build_commit(&mut conn, &repo).unwrap();
        build_commit(&mut conn, &repo).unwrap();
        assert_eq!(count(&conn, "checkout"), 1);
    }

    #[test]
    fn a_rebuild_deletes_every_row_of_the_previous_build() {
        // The first commit fills every derived table (one file is not UTF-8, so `skipped` too);
        // the second is one small document.
        let dir = tempfile::tempdir().unwrap();
        let rich = repo_with(
            dir.path(),
            &[
                (
                    "docs/a.md",
                    FILE,
                    "# A\n\n## F-1 — def\n\nF-1 [[b]] [[nokey]]\n".as_bytes(),
                ),
                ("docs/b.md", FILE, b"# B\n"),
                ("docs/Bad_Name.md", FILE, b"# Bad\n"),
                ("docs/bad-bytes.md", FILE, &[0xff]),
            ],
        );
        let (_d2, small) = fixture(&[("only.md", "# Only\n")]);

        let mut conn = open_in_memory().unwrap();
        build_commit(&mut conn, &rich).unwrap();
        for table in ["document", "entry", "edge", "chunk", "problem", "skipped"] {
            assert!(
                count(&conn, table) > 0,
                "{table} is filled by the first build"
            );
        }
        build_commit(&mut conn, &small).unwrap();
        let (fresh, _) = built(&small);
        assert_eq!(dump_all(&conn), dump_all(&fresh));
        assert_eq!(count(&conn, "document"), 1);
    }

    #[test]
    fn rules_come_from_the_commit_blob_then_the_builtin_defaults() {
        let files = [
            ("docs/research/a.md", "# A\n"),
            ("docs/scratch/b.md", "# B\n"),
            ("docs/runbooks/c.md", "# C\n"),
        ];
        // A committed rule changes a kind, and shadows the default for the same path.
        let mut with_rules = vec![(
            ".codescout/librarian.toml",
            "[[rule]]\nglob = \"**/docs/research/*.md\"\nkind = \"custom\"\nstatus = \"open\"\n\n\
             [[rule]]\nglob = \"docs/scratch/*.md\"\nkind = \"scratch\"\n",
        )];
        with_rules.extend(files);
        let (_d1, committed) = fixture(&with_rules);
        let (conn, _) = built(&committed);
        assert_eq!(doc_cell(&conn, "docs/research/a.md", "kind"), t("custom"));
        assert_eq!(doc_cell(&conn, "docs/research/a.md", "status"), t("open"));
        assert_eq!(doc_cell(&conn, "docs/scratch/b.md", "kind"), t("scratch"));
        // The built-in defaults follow the committed rules.
        assert_eq!(doc_cell(&conn, "docs/runbooks/c.md", "kind"), t("runbook"));
        let commit = open_commit(&committed, "HEAD").unwrap();
        let defaults = crate::librarian::classify::default_rules().unwrap().len();
        assert_eq!(
            rules_from_commit(&committed, &commit).unwrap().len(),
            2 + defaults
        );

        // With no `.codescout/librarian.toml` in the commit, the defaults alone apply.
        let (_d2, plain) = fixture(&files);
        let (conn, _) = built(&plain);
        assert_eq!(doc_cell(&conn, "docs/research/a.md", "kind"), t("memory"));
        assert_eq!(doc_cell(&conn, "docs/scratch/b.md", "kind"), t("unknown"));
        assert_eq!(doc_cell(&conn, "docs/runbooks/c.md", "kind"), t("runbook"));
        let commit = open_commit(&plain, "HEAD").unwrap();
        assert_eq!(rules_from_commit(&plain, &commit).unwrap().len(), defaults);

        // A committed rules file that does not parse is an error naming the file.
        let (_d3, broken) = fixture(&[(".codescout/librarian.toml", "this is = not [ toml\n")]);
        let commit = open_commit(&broken, "HEAD").unwrap();
        let err = format!("{:#}", rules_from_commit(&broken, &commit).unwrap_err());
        assert!(err.contains(".codescout/librarian.toml"), "{err}");
    }

    #[test]
    fn the_repo_name_and_key_space_come_from_the_commit_not_the_working_tree() {
        let (dir, repo) = fixture(&[
            (".codescout/repo.toml", "name = \"committed-name\"\n"),
            (".codescout/key-space.toml", "exclude = [\"contrib\"]\n"),
            ("docs/a.md", "see [[committed-name/b]]\n"),
            ("docs/b.md", "# B\n"),
            ("contrib/c.md", "# C\n"),
        ]);
        let (conn, report) = built(&repo);
        let before = dump_all(&conn);
        assert_eq!(report.documents, 2);
        assert_eq!(
            skipped_rows(&conn),
            [("contrib/c.md".to_owned(), "outside_key_space".to_owned())]
        );
        // The committed name is this repo's own, so a citation spelled with it is local.
        assert_eq!(
            edges_of(&conn, "docs/a.md"),
            [edge(0, 1, "file", Some("committed-name"), Some("b"), None)]
        );

        // Change both files in the working tree, and add the files the commit does not hold.
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        std::fs::write(
            dir.path().join(".codescout/repo.toml"),
            "name = \"working-tree-name\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join(".codescout/key-space.toml"),
            "exclude = [\"docs\"]\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join(".codescout/librarian.toml"),
            "[[rule]]\nglob = \"**/*.md\"\nkind = \"worktree\"\n",
        )
        .unwrap();
        let (again, _) = built(&repo);
        assert_eq!(before, dump_all(&again), "the working tree changed nothing");
        let name: String = again
            .query_row("SELECT repo_name FROM checkout", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "committed-name");
    }

    #[test]
    fn a_commit_without_repo_toml_uses_the_literal_repo_and_says_unconfirmed() {
        let (_dir, repo) = fixture(&[
            ("a.md", "own [[repo/b]] other [[elsewhere/b]]\n"),
            ("b.md", "# B\n"),
        ]);
        let (conn, _) = built(&repo);
        let (name, source): (String, String) = conn
            .query_row("SELECT repo_name, name_source FROM checkout", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!((name.as_str(), source.as_str()), ("repo", "unconfirmed"));
        assert_eq!(
            edges_of(&conn, "a.md"),
            [
                edge(0, 1, "file", Some("repo"), Some("b"), None),
                edge(1, 1, "cross_repo", Some("elsewhere"), Some("b"), None),
            ]
        );
    }

    #[test]
    fn a_malformed_repo_toml_is_an_error_naming_the_file() {
        let (_d0, good) = fixture(&[("ok.md", "# Ok\n")]);
        let mut conn = open_in_memory().unwrap();
        build_commit(&mut conn, &good).unwrap();
        let before = dump_all(&conn);
        let (_dir, repo) = fixture(&[
            (".codescout/repo.toml", "name = \"Bad Name\"\n"),
            ("a.md", "# A\n"),
        ]);
        let err = format!("{:#}", build_commit(&mut conn, &repo).unwrap_err());
        assert!(err.contains(".codescout/repo.toml"), "{err}");
        // The refused build touched nothing: the previous build's rows are all still there.
        assert_eq!(before, dump_all(&conn));
    }

    #[test]
    fn a_symlinked_config_file_makes_the_build_fail_loudly_naming_the_file() {
        // One config file at a time is a link in the commit; each is read through its own
        // route (repo name in `build_full`, rules, key space), and each route must refuse it.
        let mut failures: Vec<String> = Vec::new();
        for config in [
            ".codescout/repo.toml",
            ".codescout/librarian.toml",
            ".codescout/key-space.toml",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let repo = repo_with(
                dir.path(),
                &[
                    (config, LINK, b"../elsewhere.toml"),
                    ("a.md", FILE, b"# A\n"),
                ],
            );
            let mut conn = open_in_memory().unwrap();
            match build_commit(&mut conn, &repo) {
                Ok(_) => failures.push(format!("{config}: the build succeeded")),
                Err(err) => {
                    let message = format!("{err:#}");
                    if !(message.contains(config) && message.contains("symlink")) {
                        failures.push(format!("{config}: {message}"));
                    }
                }
            }
            if count(&conn, "document") != 0 {
                failures.push(format!("{config}: rows were written"));
            }
        }
        // Every config is tried before the verdict, so one run names every route that failed.
        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// R15: the build is one transaction. A failure after it began leaves the previous contents.
    #[test]
    fn a_failed_build_leaves_the_previous_contents_unchanged() {
        let (_d1, first) = fixture(&[("docs/a.md", "# A\n\n[[b]]\n"), ("docs/b.md", "# B\n")]);
        let (_d2, second) = fixture(&[("docs/c.md", "# C\n\ntext\n"), ("docs/d.md", "# D\n")]);
        let (mut conn, _) = built(&first);
        let before = dump_all(&conn);

        // A chunk insert fails part-way through the second build's write transaction.
        conn.execute_batch(
            "CREATE TEMP TRIGGER boom BEFORE INSERT ON chunk \
             BEGIN SELECT RAISE(ABORT, 'boom'); END;",
        )
        .unwrap();
        let err = build_commit(&mut conn, &second).unwrap_err();
        assert!(format!("{err:#}").contains("boom"), "{err:#}");
        assert_eq!(
            dump_all(&conn),
            before,
            "nothing of the failed build is left"
        );

        // And the same connection builds again once the fault is gone.
        conn.execute_batch("DROP TRIGGER boom").unwrap();
        build_commit(&mut conn, &second).unwrap();
        assert_ne!(dump_all(&conn), before);
    }

    /// R14: `dst_key` is the key of the document a `file` or `entry` citation resolved to.
    #[test]
    fn an_edge_stores_the_key_of_the_document_it_resolved_to() {
        let a = "# A\n\n## L-1 — local\n\nSee [[t]], [[t:T-1]], [[readme:F-1]], [[nokey]], \
                 [[same]], [[other-repo/t]], [[Bad Key!]], [[t:Z-9]], [[readme:F-2]] and L-1.\n";
        let (_dir, repo) = fixture(&[
            (".codescout/repo.toml", "name = \"home\"\n"),
            ("docs/a.md", a),
            ("docs/t.md", "# T\n\n## T-1 — entry\n"),
            ("docs/readme/README.md", "# Readme\n"),
            ("docs/readme/f1-log.md", "## F-1 — defined here\n"),
            ("docs/readme/x-log.md", "## F-2 — one\n"),
            ("docs/readme/y-log.md", "## F-2 — two\n"),
            ("docs/dup/same.md", "# one\n"),
            ("docs/other/same.md", "# two\n"),
        ]);
        let (conn, _) = built(&repo);
        let rows: Vec<(String, Option<String>)> = conn
            .prepare("SELECT kind, dst_key FROM edge WHERE src_rel_path = 'docs/a.md' ORDER BY ord")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let row = |kind: &str, dst: Option<&str>| (kind.to_owned(), dst.map(str::to_owned));
        assert_eq!(
            rows,
            [
                row("file", Some("t")),
                row("entry", Some("t")),
                // Cited through the folder index `readme`; defined in the document it owns.
                row("entry", Some("f1-log")),
                row("unknown_key", None),
                row("key_collision", None),
                row("cross_repo", None),
                row("malformed", None),
                row("undefined_token", None),
                row("ambiguous_token", None),
                row("local", None),
            ]
        );
    }

    #[test]
    fn skipped_rows_tolerate_a_repeated_path_and_keep_two_reasons() {
        // U+FFFD is valid UTF-8, so the lossy name of a non-UTF-8 entry can equal a real path.
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with_raw_tree(dir.path(), |repo, root| {
            let text = repo.blob(b"# valid\n").unwrap();
            let bad_bytes = repo.blob(&[0xff]).unwrap();
            // Two entries whose lossy name is the same `a\u{fffd}.md`, both `not_utf8`.
            root.insert(&b"a\xff.md"[..], text, FILE as i32).unwrap();
            root.insert(&b"a\xfe.md"[..], text, FILE as i32).unwrap();
            // A symlink and a non-UTF-8 file that both read `b\u{fffd}.md`: two reasons.
            root.insert(&b"b\xff.md"[..], text, LINK as i32).unwrap();
            root.insert("b\u{fffd}.md", bad_bytes, FILE as i32).unwrap();
            root.insert("ok.md", text, FILE as i32).unwrap();
        });
        let (conn, report) = built(&repo);
        assert_eq!(report.documents, 1);
        assert_eq!(
            skipped_rows(&conn),
            [
                ("a\u{fffd}.md".to_owned(), "not_utf8".to_owned()),
                ("b\u{fffd}.md".to_owned(), "not_utf8".to_owned()),
                ("b\u{fffd}.md".to_owned(), "symlink".to_owned()),
            ]
        );
        assert_eq!(report.skipped, 3, "the repeated pair is one row");
    }

    // ---- Determinism: nothing a clone's path, name, identity or time can leak into a row ----

    /// `(path, mode, bytes)` of a tree entry, owned.
    type Entry = (String, u32, Vec<u8>);

    fn borrowed(entries: &[Entry]) -> Vec<(&str, u32, &[u8])> {
        entries
            .iter()
            .map(|(path, mode, bytes)| (path.as_str(), *mode, bytes.as_slice()))
            .collect()
    }

    /// A corpus that gives every table rows and every ordering something to decide: a committed
    /// repo name, key space and rule; a folder index that owns a document; citations of most
    /// kinds; a broken frontmatter; two invalid keys; five keys that two documents each hold;
    /// a document of several chunks; and three skipped files (outside the key space, not UTF-8,
    /// a symlink).
    fn corpus() -> Vec<Entry> {
        let text =
            |path: &str, body: &str| -> Entry { (path.to_owned(), FILE, body.as_bytes().to_vec()) };
        let bug_log = "---\nkind: tracker\nstatus: archived\ntitle: Bug log\n\
                       owners: [zed, amy]\ntags: [b, a]\ntopic: bugs\ntime_scope: rolling\n---\n\
                       # Not the title\n\n## B-1 — a bug\n\nbody\n";
        let mut entries =
            vec![
            text(".codescout/repo.toml", "name = \"home\"\n"),
            text(".codescout/key-space.toml", "exclude = [\"contrib\"]\n"),
            text(
                ".codescout/librarian.toml",
                "[[rule]]\nglob = \"docs/trackers/**/*.md\"\nkind = \"tracker\"\n\
                 status = \"active\"\ntags = [\"rule-tag\", \"b\"]\n",
            ),
            text(
                "docs/trackers/README.md",
                "# Trackers\n\n## T-1 — a tracker token\n",
            ),
            text("docs/trackers/bug-log.md", bug_log),
            text(
                "docs/a.md",
                "# A\n\n## F-1 — def\n\nsee F-1, [[b]], [[home/b]], [[elsewhere/x]], [[nokey]], \
                 [[trackers:T-1]], [[bug-log:B-1]], [[dup1]], [[dup1:D-1]], [[Bad_Name]]\n",
            ),
            text("docs/b.md", "# B\n"),
            // An entry document, and two that carry an `entry_kind` and do not read as an entry
            // (no `created`): the two problem rows are stored sorted, whatever the scan order.
            text(
                "docs/entry-ok.md",
                "---\nentry_kind: finding\ntitle: Ok\nstatus: open\nstatus_since: 2026-11-01\n\
                 created: 2026-10-30\nvalid: invariant\nseverity: high\n---\n# Ok\n",
            ),
            text(
                "docs/entry-bad-b.md",
                "---\nentry_kind: finding\ntitle: B\nstatus: open\nstatus_since: 2026-11-01\n---\n# B\n",
            ),
            text(
                "docs/entry-bad-a.md",
                "---\nentry_kind: finding\ntitle: A\nstatus: open\nstatus_since: 2026-11-01\n---\n# A\n",
            ),
            // Augmented trackers. One has its sidecar committed (`corpus.yaml`: no markdown, so no
            // document of its own), one names a sidecar that is not committed (`sidecar_missing`),
            // one declares nothing readable (`augmentation_unparseable`): with the entry problems,
            // three kinds of document problem that sort by `(kind, key, rel_paths)`.
            text(
                "docs/aug-ok.md",
                "---\nkind: tracker\nexpects_augmentation: docs/augmentations/corpus.yaml\n---\n# Aug ok\n",
            ),
            text(
                "docs/augmentations/corpus.yaml",
                "prompt: P\nentry_collection: rows\nappend_mode: true\nhistory_cap: 3\n",
            ),
            text(
                "docs/aug-gone.md",
                "---\nkind: tracker\nexpects_augmentation: docs/augmentations/gone.yaml\n---\n# Aug gone\n",
            ),
            text(
                "docs/aug-bad.md",
                "---\nkind: tracker\nexpects_augmentation: ture\n---\n# Aug bad\n",
            ),
            // A two-line relation paragraph: both citations take the canonical rel `depends_on`.
            text(
                "docs/rel.md",
                "# Rel\n\n**Depends on:** [[b]]\n  and [[a:F-1]]\n",
            ),
            text(
                "docs/notes.md",
                &format!(
                    "# Notes\n\n## Events\n\n{}{}",
                    section(&event_text(
                        "n-1",
                        "note",
                        &[],
                        serde_json::json!({"text": "first\nsecond"})
                    )),
                    section(&event_text(
                        "v-1",
                        "verdict",
                        &[],
                        serde_json::json!({"outcome": "go", "score": 1.5})
                    ))
                ),
            ),
            text("docs/Bad_Name.md", "# Bad\n\n## F-9 — still indexed\n"),
            text(
                "docs/superpowers/specs/corpus-spec.md",
                &format!(
                    "---\nstatus: draft\ntitle: Corpus spec\nanchors:\n- src/lib.rs#init@signature sha256:{}\n---\n# Corpus spec\n",
                    "a".repeat(64)
                ),
            ),
            text("docs/0123456789abcdef.md", "# Hex\n"),
            text("docs/broken.md", "---\nkind: [unterminated\n---\n# Broken\n"),
            text("contrib/c.md", "# C\n"),
        ];
        for i in 1..=5 {
            for dir in ["x", "y"] {
                entries.push(text(
                    &format!("{dir}/dup{i}.md"),
                    &format!("# Dup {i} in {dir}\n\n## D-{i} — defined in {dir}\n"),
                ));
            }
        }
        let long: String = (0..60)
            .map(|i| {
                format!(
                    "Paragraph {i} of a long document.\n\n{}\n\n",
                    "filler ".repeat(12)
                )
            })
            .collect();
        entries.push(text("docs/long.md", &format!("# Long\n\n{long}")));
        entries.push(("docs/bad-bytes.md".to_owned(), FILE, vec![0x66, 0xff, 0xfe]));
        entries.push(("docs/link.md".to_owned(), LINK, b"a.md".to_vec()));
        entries
    }

    /// The corpus really exercises what the determinism tests claim to compare: every table has
    /// rows, the edges cover several kinds, and a document has more than one chunk.
    fn assert_corpus_is_not_vacuous(dump: &std::collections::BTreeMap<String, Vec<Vec<String>>>) {
        for table in [
            "anchor",
            "checkout",
            "document",
            "entry",
            "edge",
            "chunk",
            "problem",
            "skipped",
            "event",
            "entry_doc",
            "augmentation",
            "doc_history",
            "history_meta",
        ] {
            assert!(!dump[table].is_empty(), "the corpus gives {table} no rows");
        }
        let kinds: std::collections::BTreeSet<&str> =
            dump["edge"].iter().map(|row| row[3].as_str()).collect();
        assert!(kinds.len() >= 4, "edge kinds: {kinds:?}");
        assert!(
            dump["edge"].iter().any(|row| row[8] != "N"),
            "no edge of the corpus carries a rel"
        );
        assert!(
            dump["chunk"].iter().any(|row| row[2] != "I:0"),
            "no document has a second chunk"
        );
    }

    /// Build `sha` of the repository at `clone` (opened by its own path) into a new index file.
    fn build_clone(clone: &Path, sha: &str, index_file: &Path) -> (Connection, BuildReport) {
        let repo = git2::Repository::open(clone).unwrap();
        let commit = open_commit(&repo, sha).unwrap();
        let mut conn = open_index(index_file).unwrap();
        let report = build_full(
            &mut conn,
            &BuildInput::from_commit(&repo, &commit, clone).unwrap(),
        )
        .unwrap();
        (conn, report)
    }

    /// The commit a repository's `HEAD` names.
    fn head_sha(repo_path: &Path) -> String {
        let repo = git2::Repository::open(repo_path).unwrap();
        let id = repo.head().unwrap().peel_to_commit().unwrap().id();
        id.to_string()
    }

    /// `checkout.root`, the one column that carries a path.
    fn recorded_root(conn: &Connection) -> String {
        conn.query_row("SELECT root FROM checkout", [], |r| r.get(0))
            .unwrap()
    }

    /// `problem` rows in the order they were stored, which `dump_all` (it sorts every table)
    /// cannot see: `problem` is the one derived table with a rowid.
    fn problems_in_insert_order(conn: &Connection) -> Vec<(String, Option<String>, String)> {
        conn.prepare("SELECT kind, \"key\", rel_paths FROM problem ORDER BY rowid")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn two_clones_at_one_commit_dump_identically() {
        let parent = tempfile::tempdir().unwrap();
        let origin = parent.path().join("origin-5d2e");
        let alpha = parent.path().join("clone-alpha-7f3a");
        let beta = parent.path().join("clone-beta-91cc");
        let entries = corpus();
        repo_with(&origin, &borrowed(&entries));
        clone_repo(&origin, &alpha);
        clone_repo(&origin, &beta);
        // Two different people at two different machines: each clone has its own identity.
        for (clone, name, email) in [
            (&alpha, "Alice Alpha", "alice@alpha.invalid"),
            (&beta, "Bob Beta", "bob@beta.invalid"),
        ] {
            git(clone, &["config", "user.name", name]);
            git(clone, &["config", "user.email", email]);
            assert_eq!(git(clone, &["config", "user.email"]).trim(), email);
        }

        let sha = head_sha(&origin);
        assert_eq!(head_sha(&alpha), sha, "the clone is at the commit");
        assert_eq!(head_sha(&beta), sha, "the clone is at the commit");
        let (conn_a, report_a) = build_clone(&alpha, &sha, &parent.path().join("index-a.sqlite"));
        let (conn_b, report_b) = build_clone(&beta, &sha, &parent.path().join("index-b.sqlite"));

        let dump_a = dump_all(&conn_a);
        assert_corpus_is_not_vacuous(&dump_a);
        assert_eq!(report_a, report_b);
        assert_eq!(dump_a, dump_all(&conn_b));
        // The two builds did differ in what the dump leaves out: where each clone lies.
        assert_ne!(recorded_root(&conn_a), recorded_root(&conn_b));
    }

    #[test]
    fn the_same_tree_committed_on_different_days_by_different_identities_dumps_identically() {
        let entries = corpus();
        let (dir_a, dir_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        // Author and committer differ within a commit, and the two commits differ in the day,
        // the time zone, the people and the message.
        let sig = |name: &str, email: &str, seconds: i64, offset_minutes: i32| {
            git2::Signature::new(name, email, &git2::Time::new(seconds, offset_minutes)).unwrap()
        };
        let repo_a = repo_with_commit(
            dir_a.path(),
            &borrowed(&entries),
            &sig("Alice Early", "alice@early.invalid", 1_262_304_000, 120),
            &sig("Carol Committer", "carol@early.invalid", 1_262_390_400, 120),
            "the first message",
        );
        let repo_b = repo_with_commit(
            dir_b.path(),
            &borrowed(&entries),
            &sig("Bob Late", "bob@late.invalid", 1_893_456_000, -300),
            &sig("Dave Deployer", "dave@late.invalid", 1_893_542_400, -300),
            "a different message entirely",
        );
        let tree_of_head =
            |repo: &git2::Repository| repo.head().unwrap().peel_to_commit().unwrap().tree_id();
        assert_eq!(tree_of_head(&repo_a), tree_of_head(&repo_b), "one tree");
        assert_ne!(
            head_sha(dir_a.path()),
            head_sha(dir_b.path()),
            "two commits: the test cannot pass by an accident of identical history"
        );

        let (conn_a, report_a) = built(&repo_a);
        let (conn_b, report_b) = built(&repo_b);
        let (all_a, all_b) = (dump_all(&conn_a), dump_all(&conn_b));
        assert_corpus_is_not_vacuous(&all_a);
        assert_eq!(report_a, report_b);
        // The derived answer about the tree is one.
        assert_eq!(dump_tree(&conn_a), dump_tree(&conn_b));
        // The two commits have two histories, and the history tables are where that shows.
        assert_ne!(all_a, all_b);
        assert_ne!(all_a["history_meta"], all_b["history_meta"]);
        assert_ne!(all_a["doc_history"], all_b["doc_history"]);
        // The commit id is excluded from the dump by design, and it is what differs.
        let sha_of = |conn: &Connection| -> String {
            conn.query_row("SELECT commit_sha FROM checkout", [], |r| r.get(0))
                .unwrap()
        };
        assert_ne!(sha_of(&conn_a), sha_of(&conn_b));
    }

    #[test]
    fn the_checkout_row_is_the_only_place_a_path_appears() {
        let parent = tempfile::tempdir().unwrap();
        let origin = parent.path().join("origin-5d2e");
        let clone = parent.path().join("clone-alpha-7f3a");
        let entries = corpus();
        repo_with(&origin, &borrowed(&entries));
        clone_repo(&origin, &clone);
        let sha = head_sha(&clone);
        let (conn, _) = build_clone(&clone, &sha, &parent.path().join("index.sqlite"));

        // What a clone's whereabouts could be spelled as: its own name and path, the directory
        // that holds it (the one thing two sibling clones share), and the repo it was cloned from.
        let parent_path = parent.path().to_string_lossy().into_owned();
        let parent_name = parent
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let clone_path = clone.to_string_lossy().into_owned();
        let needles = [
            "clone-alpha-7f3a",
            clone_path.as_str(),
            parent_path.as_str(),
            parent_name.as_str(),
            "origin-5d2e",
        ];

        // Every string `dump_all` returns: the table names, then every rendered cell.
        let dump = dump_all(&conn);
        assert_corpus_is_not_vacuous(&dump);
        let mut strings: Vec<&str> = Vec::new();
        for (table, rows) in &dump {
            strings.push(table);
            strings.extend(rows.iter().flatten().map(String::as_str));
        }
        let in_dump = strings.len();
        assert!(in_dump > 500, "the search covers the whole dump: {in_dump}");
        for needle in needles {
            for s in &strings {
                assert!(!s.contains(needle), "{needle:?} is in the dump value {s:?}");
            }
        }
        // The dump leaves `checkout.root` and `checkout.commit_sha` out: the one row it shows has
        // the other four columns (the inputs digest is the fourth).
        assert_eq!(dump["checkout"].len(), 1);
        assert_eq!(dump["checkout"][0].len(), 4);

        // What the dump leaves out is searched too: `parse_cache` and `checkout.commit_sha`.
        let leftovers: Vec<String> = {
            let mut out = Vec::new();
            let mut cache = conn.prepare("SELECT * FROM parse_cache").unwrap();
            let columns = cache.column_count();
            let rows = cache
                .query_map([], |row| {
                    (0..columns)
                        .map(|i| row.get::<_, Value>(i))
                        .collect::<Result<Vec<_>, _>>()
                })
                .unwrap();
            for row in rows {
                out.extend(row.unwrap().into_iter().map(|v| format!("{v:?}")));
            }
            let sha_column: String = conn
                .query_row("SELECT commit_sha FROM checkout", [], |r| r.get(0))
                .unwrap();
            out.push(sha_column);
            out
        };
        assert!(leftovers.len() > 100, "{}", leftovers.len());
        for needle in needles {
            for s in &leftovers {
                assert!(!s.contains(needle), "{needle:?} is in a stored value");
            }
        }

        // The column that does carry the path still does, and carries all of it: were the
        // exclusion in `dump_all` to stop hiding it, the search above would find it.
        let root = recorded_root(&conn);
        assert_eq!(root, clone_path);
        assert!(root.contains("clone-alpha-7f3a"), "{root}");
    }

    #[test]
    fn build_order_does_not_change_the_dump() {
        let dir = tempfile::tempdir().unwrap();
        let entries = corpus();
        let repo = repo_with(dir.path(), &borrowed(&entries));
        let commit = open_commit(&repo, "HEAD").unwrap();
        let input = BuildInput::from_commit(&repo, &commit, Path::new(ROOT)).unwrap();
        let natural_order: Vec<String> = scan_commit(&repo, &commit, &input.space)
            .unwrap()
            .into_iter()
            .map(|f| f.rel_path)
            .collect();

        // Fixed permutations, not a random shuffle: a failure repeats.
        type Permute = fn(&mut Vec<ScannedFile>);
        let permutations: [(&str, Permute); 4] = [
            ("as scanned", |_| {}),
            ("reversed", |files| files.reverse()),
            ("rotated by five", |files| files.rotate_left(5)),
            ("by blob hash", |files| {
                files.sort_by(|a, b| a.sha256.cmp(&b.sha256))
            }),
        ];
        let mut builds = Vec::new();
        for (name, permute) in permutations {
            let order = std::cell::RefCell::new(Vec::new());
            let mut conn = open_in_memory().unwrap();
            let report = rebuild_from(
                &mut conn,
                &input,
                &Parser::PRODUCTION,
                false,
                None,
                &|| {
                    let mut files = scan_commit(&repo, &commit, &input.space)?;
                    permute(&mut files);
                    *order.borrow_mut() = files.iter().map(|f| f.rel_path.clone()).collect();
                    Ok(files)
                },
                &[],
            )
            .unwrap();
            let order = order.into_inner();
            if name == "as scanned" {
                assert_eq!(order, natural_order);
            } else {
                assert_ne!(order, natural_order, "{name} is a different order");
            }
            builds.push((name, conn, report));
        }

        let (_, first, first_report) = &builds[0];
        let expected_dump = dump_all(first);
        assert_corpus_is_not_vacuous(&expected_dump);
        // Stored in a fixed order whatever the scan order was: the invalid keys by path, then the
        // keys held twice by key. Five of the latter, so that an order taken from a hash map would
        // not be this one by luck.
        let mut expected_problems = vec![
            (
                "invalid_key".to_owned(),
                Some("0123456789abcdef".to_owned()),
                r#"["docs/0123456789abcdef.md"]"#.to_owned(),
            ),
            (
                "invalid_key".to_owned(),
                Some("bad_name".to_owned()),
                r#"["docs/Bad_Name.md"]"#.to_owned(),
            ),
        ];
        for i in 1..=5 {
            expected_problems.push((
                "duplicate_key".to_owned(),
                Some(format!("dup{i}")),
                format!(r#"["x/dup{i}.md","y/dup{i}.md"]"#),
            ));
        }
        // Then the documents' own problems, sorted by kind, then key: the unreadable declaration,
        // the unparsed entry documents, the sidecar that is not committed.
        expected_problems.push((
            "augmentation_unparseable".to_owned(),
            Some("aug-bad".to_owned()),
            r#"["docs/aug-bad.md"]"#.to_owned(),
        ));
        for stem in ["a", "b"] {
            expected_problems.push((
                "entry_unparsed".to_owned(),
                Some(format!("entry-bad-{stem}")),
                format!(r#"["docs/entry-bad-{stem}.md"]"#),
            ));
        }
        expected_problems.push((
            "sidecar_missing".to_owned(),
            Some("aug-gone".to_owned()),
            r#"["docs/aug-gone.md","docs/augmentations/gone.yaml"]"#.to_owned(),
        ));
        for (name, conn, report) in &builds {
            assert_eq!(report, first_report, "{name}: report");
            assert_eq!(dump_all(conn), expected_dump, "{name}: dump");
            assert_eq!(
                problems_in_insert_order(conn),
                expected_problems,
                "{name}: problem rows in the order stored"
            );
        }
    }

    #[test]
    fn a_working_tree_edit_that_is_not_committed_changes_nothing() {
        let parent = tempfile::tempdir().unwrap();
        let origin = parent.path().join("origin-5d2e");
        let clone = parent.path().join("clone-alpha-7f3a");
        let entries = corpus();
        repo_with(&origin, &borrowed(&entries));
        clone_repo(&origin, &clone);
        let sha = head_sha(&clone);
        let (before_conn, before_report) =
            build_clone(&clone, &sha, &parent.path().join("before.sqlite"));
        let before = dump_all(&before_conn);
        assert_corpus_is_not_vacuous(&before);

        // Edit what the commit holds, add what it does not, and change the three config files.
        // Two of the changes are also staged: the index is not the commit either.
        let edits = [
            (
                "docs/a.md",
                "# A, edited\n\nnothing of the commit's text is left [[b]]\n",
            ),
            (
                "docs/untracked-note.md",
                "# Not in any commit\n\n## U-1 — untracked\n",
            ),
            (".codescout/repo.toml", "name = \"working-tree-name\"\n"),
            (".codescout/key-space.toml", "exclude = [\"docs\"]\n"),
            (
                ".codescout/librarian.toml",
                "[[rule]]\nglob = \"**/*.md\"\nkind = \"worktree\"\n",
            ),
            (
                "docs/trackers/bug-log.md",
                "# Staged, not committed\n\n## S-1 — staged\n",
            ),
            ("docs/staged-new.md", "# New and staged\n"),
            // The sidecar of `docs/aug-ok.md`: the shape is read from the commit, not from here.
            ("docs/augmentations/corpus.yaml", "prompt: working tree\n"),
        ];
        for (rel, body) in edits {
            std::fs::write(clone.join(rel), body).unwrap();
        }
        std::fs::remove_file(clone.join("docs/b.md")).unwrap();
        git(
            &clone,
            &["add", "docs/trackers/bug-log.md", "docs/staged-new.md"],
        );
        // The edits are on disk, and git sees them as uncommitted changes of the one checkout.
        for (rel, body) in edits {
            assert_eq!(
                std::fs::read_to_string(clone.join(rel)).unwrap(),
                body,
                "{rel}"
            );
        }
        assert!(!clone.join("docs/b.md").exists());
        let status = git(&clone, &["status", "--porcelain"]);
        for line in [
            " M docs/a.md",
            "?? docs/untracked-note.md",
            " M .codescout/repo.toml",
            " M .codescout/key-space.toml",
            " M .codescout/librarian.toml",
            " D docs/b.md",
            "M  docs/trackers/bug-log.md",
            "A  docs/staged-new.md",
            " M docs/augmentations/corpus.yaml",
        ] {
            assert!(
                status.lines().any(|l| l == line),
                "{line:?} not in:\n{status}"
            );
        }
        assert_eq!(head_sha(&clone), sha, "nothing was committed");

        let (after_conn, after_report) =
            build_clone(&clone, &sha, &parent.path().join("after.sqlite"));
        assert_eq!(before_report, after_report);
        assert_eq!(
            before,
            dump_all(&after_conn),
            "the working tree changed nothing"
        );
        let name: String = after_conn
            .query_row("SELECT repo_name FROM checkout", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "home", "the committed name, not the edited file's");
    }

    /// A measurement, not a regression test: the derived index of THIS checkout's HEAD, built
    /// through `BuildInput::from_commit` and `build_full` and printed with every count. Run it with
    /// `cargo test --lib derived_index_of_this_repo -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement of this repository's HEAD: run with --ignored --nocapture"]
    fn derived_index_of_this_repo() {
        const KNOWN_EDGE_KINDS: [&str; 9] = [
            "file",
            "entry",
            "local",
            "unknown_key",
            "key_collision",
            "undefined_token",
            "ambiguous_token",
            "cross_repo",
            "malformed",
        ];
        const KNOWN_SKIP_REASONS: [&str; 3] = ["not_utf8", "symlink", "outside_key_space"];

        let repo = git2::Repository::discover(env!("CARGO_MANIFEST_DIR")).unwrap();
        let root = std::fs::canonicalize(repo.workdir().unwrap()).unwrap();
        // The index goes to a temp file outside the repository.
        let scratch = tempfile::tempdir().unwrap();
        assert!(
            !std::fs::canonicalize(scratch.path())
                .unwrap()
                .starts_with(&root),
            "the scratch index must lie outside {}",
            root.display()
        );
        let mut conn = open_index(&scratch.path().join("derived.db")).unwrap();
        let commit = open_commit(&repo, "HEAD").unwrap();
        let report = build_full(
            &mut conn,
            &BuildInput::from_commit(&repo, &commit, &root).unwrap(),
        )
        .unwrap();
        assert_report_matches_tables(&conn, &report);

        let grouped = |sql: &str| -> Vec<(String, usize)> {
            conn.prepare(sql)
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize)))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        let edges = grouped("SELECT kind, count(*) FROM edge GROUP BY kind ORDER BY kind");
        let problems = grouped("SELECT kind, count(*) FROM problem GROUP BY kind ORDER BY kind");
        let skipped =
            grouped("SELECT reason, count(*) FROM skipped GROUP BY reason ORDER BY reason");
        let (name, name_source, rules_source): (String, String, String) = conn
            .query_row(
                "SELECT repo_name, name_source, rules_source FROM checkout",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        println!("commit {} in {}", commit.id(), root.display());
        println!("repo_name {name} ({name_source}), rules_source {rules_source}");
        println!("{report:?}");
        println!(
            "documents {}, entries {}, edges {}, chunks {}, problems {}, skipped {}",
            report.documents,
            report.entries,
            report.edges,
            report.chunks,
            report.problems,
            report.skipped
        );
        println!("edges by kind: {edges:?}");
        println!("problems by kind: {problems:?}");
        println!("skipped by reason: {skipped:?}");

        // The other tables E2 added, and the history walk on its own (a second walk, timed).
        let rels =
            grouped("SELECT coalesce(rel, '(none)'), count(*) FROM edge GROUP BY rel ORDER BY rel");
        let started = std::time::Instant::now();
        let walked = history::walk(&repo, &commit).unwrap();
        let walk_ms = started.elapsed().as_millis();
        println!(
            "event {}, entry_doc {}, augmentation {}, doc_history {}",
            count(&conn, "event"),
            count(&conn, "entry_doc"),
            count(&conn, "augmentation"),
            count(&conn, "doc_history")
        );
        println!("edges by rel: {rels:?}");
        println!("history walk: {walk_ms} ms, {} rows", walked.rows.len());
        assert!(
            count(&conn, "doc_history") > 0,
            "no history row for any document of HEAD"
        );
        assert_eq!(
            count(&conn, "doc_history"),
            walked.rows.len(),
            "the build stored the walk"
        );
        assert!(report.documents > 0, "no document in HEAD's tree");
        assert_eq!(
            edges.iter().map(|(_, n)| n).sum::<usize>(),
            report.edges,
            "the per-kind edge counts sum to the total"
        );
        for (kind, _) in &edges {
            assert!(
                KNOWN_EDGE_KINDS.contains(&kind.as_str()),
                "edge kind {kind}"
            );
        }
        for (reason, _) in &skipped {
            assert!(
                KNOWN_SKIP_REASONS.contains(&reason.as_str()),
                "skip reason {reason}"
            );
        }
    }

    /// A measurement, not a regression test: the first-parent history walk of THIS checkout's
    /// HEAD, timed and counted. Run it with
    /// `cargo test --lib history_walk_of_this_repo -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement of this repository's HEAD: run with --ignored --nocapture"]
    fn history_walk_of_this_repo() {
        let repo = git2::Repository::discover(env!("CARGO_MANIFEST_DIR")).unwrap();
        let commit = open_commit(&repo, "HEAD").unwrap();
        let started = std::time::Instant::now();
        let walked = history::walk(&repo, &commit).unwrap();
        let walk_ms = started.elapsed().as_millis();
        let paths: std::collections::BTreeSet<&str> =
            walked.rows.iter().map(|r| r.rel_path.as_str()).collect();
        let deepest = walked.rows.iter().map(|r| r.walk_pos).max();
        println!(
            "history walk of {}: {walk_ms} ms, {} rows, {} paths, deepest walk_pos {deepest:?}, \
             shallow {}",
            commit.id(),
            walked.rows.len(),
            paths.len(),
            walked.shallow
        );
        assert!(!walked.rows.is_empty(), "no history row for any document");
        assert_eq!(walked.shallow, repo.is_shallow());
    }

    #[test]
    fn kg_prose_decontamination_frontmatter_refs_and_anchors_project_into_derived_db() {
        let hash = "c".repeat(64);
        let readme = "---\ntitle: Cases\nlifetime: ledger\nentry_kinds: [fragment, feature]\n\
            statuses: {current: open, dropped: terminal}\ninitial_status: current\n\
            fields:\n  case_ref: {type: ref, to: cases}\n  many_refs: {type: ref, to: cases, many: true}\n\
            relations:\n  provides: {to_types: [feature]}\n---\n";
        let frag = format!(
            "---\nentry_kind: fragment\ntitle: Frag\nstatus: current\nstatus_since: 2026-12-01\n\
             created: 2026-12-01\ncase_ref: feat-1\nmany_refs: [feat-1, missing-feat]\n\
             anchors:\n- src/foo.rs#bar@signature sha256:{hash}\n- docs/g.md#@seg-one sha256:{hash}\n---\n\
             **Root cause:** explained in [[feat-1]]\n\n\
             **Fix wanted:** see [[feat-1]]\n\n\
             **Blocks:** [[feat-1]]\n\n\
             **Waits on:** [[feat-1]]\n\n\
             **Provides:** [[feat-1]]\n"
        );
        let feat =
            "---\nentry_kind: feature\ntitle: Feat\nstatus: current\nstatus_since: 2026-12-01\n\
            created: 2026-12-01\n---\nFeature.\n";
        let spec = format!(
            "---\nstatus: draft\ntitle: Spec\nanchors:\n- src/foo.rs sha256:{hash}\n---\n# Spec\n"
        );
        let (_dir, repo) = fixture(&[
            ("docs/boxes/ce/cases/readme.md", readme),
            ("docs/boxes/ce/cases/frag-1.md", &frag),
            ("docs/boxes/ce/cases/feat-1.md", feat),
            ("docs/superpowers/specs/s1.md", &spec),
        ]);
        let (conn, _) = built(&repo);

        type KgRow = (
            i64,
            String,
            Option<String>,
            String,
            Option<String>,
            Option<String>,
        );
        let rows: Vec<KgRow> = conn
            .prepare(
                "SELECT line, kind, rel, origin, canonical_rel, direction \
                 FROM edge WHERE src_rel_path = 'docs/boxes/ce/cases/frag-1.md' ORDER BY ord",
            )
            .unwrap()
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();

        assert_eq!(
            rows,
            [
                // `**Root cause:**` and `**Fix wanted:**` de-contaminate to `prose_cite`
                (13, "file".into(), None, "prose_cite".into(), None, None),
                (15, "file".into(), None, "prose_cite".into(), None, None),
                // `**Blocks:**` normalizes to `depends_on` (`inverse`)
                (
                    17,
                    "file".into(),
                    Some("blocks".into()),
                    "body_rel".into(),
                    Some("depends_on".into()),
                    Some("inverse".into()),
                ),
                // `**Waits on:**` normalizes to `depends_on` (`forward`)
                (
                    19,
                    "file".into(),
                    Some("waits_on".into()),
                    "body_rel".into(),
                    Some("depends_on".into()),
                    Some("forward".into()),
                ),
                // `**Provides:**` is declared in `relations:` of the collection
                (
                    21,
                    "file".into(),
                    Some("provides".into()),
                    "body_rel".into(),
                    Some("provides".into()),
                    Some("forward".into()),
                ),
                // Frontmatter `type: ref` fields (`line = 0`, `origin = 'frontmatter_ref'`)
                (
                    0,
                    "file".into(),
                    Some("case_ref".into()),
                    "frontmatter_ref".into(),
                    Some("case_ref".into()),
                    Some("forward".into()),
                ),
                (
                    0,
                    "file".into(),
                    Some("many_refs".into()),
                    "frontmatter_ref".into(),
                    Some("many_refs".into()),
                    Some("forward".into()),
                ),
                (
                    0,
                    "unknown_key".into(),
                    Some("many_refs".into()),
                    "frontmatter_ref".into(),
                    Some("many_refs".into()),
                    Some("forward".into()),
                ),
            ]
        );

        let anchors: Vec<(String, i64, String, Option<String>, String, String)> = conn
            .prepare(
                "SELECT src_rel_path, ord, target_path, target_fragment, kind, anchor_scope \
                 FROM anchor ORDER BY src_rel_path, ord",
            )
            .unwrap()
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            anchors,
            [
                (
                    "docs/boxes/ce/cases/frag-1.md".into(),
                    0,
                    "src/foo.rs".into(),
                    Some("bar".into()),
                    "symbol".into(),
                    "signature".into(),
                ),
                (
                    "docs/boxes/ce/cases/frag-1.md".into(),
                    1,
                    "docs/g.md".into(),
                    Some("@seg-one".into()),
                    "segment".into(),
                    "full".into(),
                ),
                (
                    "docs/superpowers/specs/s1.md".into(),
                    0,
                    "src/foo.rs".into(),
                    None,
                    "file".into(),
                    "full".into(),
                ),
            ]
        );
    }
}
