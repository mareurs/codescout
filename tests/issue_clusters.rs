//! Gates on the `IC-N` defect-class ledger: every tracked open bug file declares exactly one
//! known class, and every count the ledger publishes matches the corpus it summarises.
//!
//! `docs/issues/` answers what is broken; the `IC-N` ledger
//! (`docs/trackers/issue-clusters.md`) answers what a set of bugs has in common. That
//! second question is only answerable if every bug carries a `cluster/<slug>` tag, and a
//! convention that depends on being *read* is the failure that retired this repo's
//! hand-maintained bug index in 2026-05-18 and rotted the `BL-N` queue's sequencing notes.
//! This is the check that runs when nobody is worried.
//!
//! Scope is deliberately narrow, and each bound was measured on 2026-08-31:
//!
//! - **Tracked files only.** An untracked file is a peer session's in-flight work on a
//!   shared checkout. Gating on the working tree would let one session's unfinished bug
//!   file red another session's build, which is the very class `IC-1` describes.
//! - **`docs/issues/*.md` only, never `archive/`.** 416 archived files legitimately carry
//!   no tag: the nine classes were derived from the open backlog, and 279 archived files
//!   in the backfilled window match none of them. Forcing a fit would corrupt the counts
//!   that promotion reads, so absence there is a deliberate answer rather than a gap.
//!
//! The **count** gate below reads a deliberately WIDER population — open *and* archive — because
//! a class's `n` is its whole membership, and promotion reads that number. The two scopes must
//! not be merged: [`tracked_open_bug_files`] for tag validity, [`tracked_all_bug_files`] for
//! counts. Merging them would either red the gate on 416 legitimately untagged archive files, or
//! silently under-count every class by its archived members.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every path's content, read from the git INDEX in one `git cat-file --batch` call.
///
/// One subprocess for the whole corpus rather than one per file — `tracked_all_bug_files`
/// alone is 900+ paths, and a `git show :<path>` per entry measured ~2.3s over that
/// population (2026-09-19) against effectively no measurable time for the batched form.
/// Mirrors `scripts/pre-commit-ledger-counts.py`'s `_prime_index`, which made the same
/// choice for the same reason.
///
/// **The stdin write happens on its own thread, and that is load-bearing, not tidiness.**
/// A first version wrote the whole request to the child's stdin before reading any of its
/// stdout — over 900 paths' worth of frontmatter that output exceeds the OS pipe buffer, so
/// `git cat-file --batch` blocked writing to its (full) stdout while this process blocked
/// writing to its (full) stdin: a deadlock, measured directly (2026-09-19 — the naive form
/// hung past a 120s timeout on the live `docs/issues` corpus and had to be killed). Writing
/// on a separate thread while the main thread drains stdout is the standard fix for exactly
/// this shape of two-way pipe.
///
/// A path absent from the index is simply missing from the returned map — callers treat
/// that the same way they treated `std::fs::read_to_string`'s `Err` before this existed.
fn read_index_blobs(repo: &std::path::Path, paths: &[String]) -> BTreeMap<String, String> {
    let mut blobs = BTreeMap::new();
    if paths.is_empty() {
        return blobs;
    }
    let mut stdin_body = String::new();
    for p in paths {
        stdin_body.push(':');
        stdin_body.push_str(p);
        stdin_body.push('\n');
    }
    let mut child = std::process::Command::new("git")
        .args(["cat-file", "--batch"])
        .current_dir(repo)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("git cat-file --batch failed to spawn — this gate needs a git checkout");
    let mut stdin = child.stdin.take().expect("stdin was requested as piped");
    let writer = std::thread::spawn(move || {
        // A closed/broken pipe here (e.g. the child exited early) is reported by
        // `wait_with_output`'s exit status below — ignore the write error itself rather than
        // panicking on a thread whose failure the main thread cannot see.
        let _ = stdin.write_all(stdin_body.as_bytes());
    });
    let out = child
        .wait_with_output()
        .expect("git cat-file --batch failed to run to completion");
    writer
        .join()
        .expect("stdin-writer thread for git cat-file --batch panicked");
    assert!(
        out.status.success(),
        "git cat-file --batch exited {:?}",
        out.status.code()
    );

    let buf = out.stdout;
    let mut i = 0usize;
    for p in paths {
        let Some(rel_nl) = buf[i..].iter().position(|&b| b == b'\n') else {
            break;
        };
        let nl = i + rel_nl;
        let header = String::from_utf8_lossy(&buf[i..nl]);
        // A path absent from the index prints `:<path> missing` with no body.
        if header.ends_with("missing") || header.ends_with("ambiguous") {
            i = nl + 1;
            continue;
        }
        let Some(size_str) = header.rsplit(' ').next() else {
            break;
        };
        let Ok(size) = size_str.parse::<usize>() else {
            break;
        };
        let body_start = nl + 1;
        let body_end = body_start + size;
        if body_end > buf.len() {
            break;
        }
        blobs.insert(
            p.clone(),
            String::from_utf8_lossy(&buf[body_start..body_end]).into_owned(),
        );
        i = body_end + 1; // the newline git writes after the contents
    }
    blobs
}

const LEDGER: &str = "docs/trackers/issue-clusters.md";

/// The per-class files. Since 2026-09-02 the ledger is an **Index file plus one file per
/// class**: `docs/trackers/issue-clusters.md` keeps the preamble, conventions and Index
/// table, and each `## IC-N — <title>` section lives in its own file here.
///
/// The split was a **pure relocation** — every section byte-identical to what it replaced.
/// It exists because that one file was the repo's contention head: **16 distinct sessions,
/// 53 commits in a day**, 3× the next file. Removing the stored count earlier the same day
/// fixed the *gate* coupling and not the *file* coupling (19 commits from 9 sessions in the
/// 2.5h after). Two sessions amending two classes now touch two files.
/// See `docs/boxes/knowledge/adr/2026-11-23-contention-between-sessions-is-cut-at-the-artifact-one-file.md`.
const LEDGER_DIR: &str = "docs/trackers/issue-clusters";

/// Index file + every class file, concatenated in a stable order — read from the git
/// **index**, not the working tree.
///
/// **Why the index and not the worktree.** `docs/issues/archive/2026-09-01-cluster-count-gate-lists-the-index-but-reads-the-worktree.md`
/// reported the corpus side of this comparison reading the index for its file *list* while
/// reading *content* — including the ledger, here — from the worktree, so a peer's in-flight
/// edit to either side of the comparison could move it independently mid-run. The fix chosen
/// here is to make **every** read in the comparison index-scoped: `tracked_all_bug_files`
/// already lists from the index, `actual_counts` now reads content from it too (see there),
/// and this function follows so the ledger side matches. Index-scoping also matches
/// `scripts/pre-commit-ledger-counts.py`'s own default (*"This reads the INDEX and nothing
/// else"*), so an interactive `cargo test` run and the pre-commit hook judge the same
/// question: what would be committed right now, not what happens to be on disk mid-edit.
///
/// **The parsers are unchanged by the split — only what they are pointed at moved.** That is
/// deliberate: `the_ledger_parsers_agree_on_a_fixture` pins them against the Python mirror in
/// `scripts/pre-commit-ledger-counts.py`, and rewriting a parser while the corpus moved under
/// it would have needed that pinning re-established at the moment it was most needed.
///
/// Concatenation is sound because every parser here is **line-anchored** — `**Slug:**`,
/// `**Members:**`, `| IC-N |` rows and `## IC-N —` headings are all recognised at line start,
/// so none can straddle the join between two files. A parser matching across lines would need
/// a per-file loop instead.
fn ledger_text_at(repo: &std::path::Path) -> String {
    let dir_rel = format!("{LEDGER_DIR}/");
    let out = Command::new("git")
        .args(["ls-files", LEDGER, &dir_rel])
        .current_dir(repo)
        .output()
        .expect("git ls-files failed to run — this gate needs a git checkout");
    assert!(
        out.status.success(),
        "git ls-files exited {:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    let mut files: Vec<String> = dedup_ls_files(&String::from_utf8_lossy(&out.stdout))
        .into_iter()
        .filter(|p| p.ends_with(".md"))
        .collect();
    // Sorted so the concatenation is deterministic: unordered `git ls-files` output would make
    // any failure message depend on iteration order. LEDGER sorts first (it has no directory
    // component ahead of "docs/trackers/issue-clusters/"'s own contents by construction below),
    // so it is placed explicitly rather than relying on string ordering across two directories.
    files.sort();
    let has_ledger = files.iter().any(|p| p == LEDGER);
    assert!(
        has_ledger,
        "{LEDGER} is not in the git index — is it untracked or deleted?"
    );
    let class_files: Vec<&String> = files.iter().filter(|p| p.as_str() != LEDGER).collect();
    // LOAD-BEARING, and the reason it is an assert rather than a comment: if this directory
    // were empty or misnamed, every count below would parse the Index alone and report a
    // clean zero. `no_class_field_states_a_bare_n` is an ABSENCE assertion, so it is monotone
    // under exactly that failure — it would pass, forever, on a corpus it never read. This
    // asserts the population is non-empty, without which absence means nothing.
    assert!(
        !class_files.is_empty(),
        "no class files under {LEDGER_DIR} in the index — every absence assertion below would pass vacuously"
    );

    let mut all_paths: Vec<String> = vec![LEDGER.to_string()];
    all_paths.extend(class_files.into_iter().cloned());
    let blobs = read_index_blobs(repo, &all_paths);

    let mut parts = Vec::with_capacity(all_paths.len());
    for p in &all_paths {
        let content = blobs.get(p).unwrap_or_else(|| {
            panic!("{p} is listed by git ls-files but absent from the index blob read")
        });
        parts.push(content.clone());
    }
    parts.join("\n")
}

fn ledger_text() -> String {
    ledger_text_at(&repo_root())
}

/// What is wrong with one bug file's class declaration, if anything.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Ok(String),
    /// No `cluster/` tag in frontmatter.
    Missing,
    /// More than one. Counts stop being additive, and the counts drive promotion.
    Multiple(Vec<String>),
    /// A slug the ledger does not define — a typo reads as a real class of size one.
    Unknown(String),
}

/// The `cluster/<slug>` inside the first backtick pair of a `**Slug:**` line's tail.
///
/// Shared by [`valid_slugs`] and [`parse_bare_n_claims`] so the two cannot disagree about what
/// a slug declaration looks like — the second reads the same lines to key its counts, and a
/// private copy here would be the exact drift the hook-agreement tests exist to prevent one
/// layer up.
fn backticked_cluster_slug(rest: &str) -> Option<String> {
    let start = rest.find('`')? + 1;
    let end = rest[start..].find('`')? + start;
    rest[start..end].strip_prefix("cluster/").map(str::to_owned)
}

/// The closed set of slugs, read from the ledger's `**Slug:**` declarations.
///
/// The ledger is the single source of truth: renaming a class there is what makes the
/// gate accept the new name, so the two can never drift.
fn valid_slugs() -> BTreeSet<String> {
    let text = ledger_text();
    text.lines()
        .filter_map(|l| l.strip_prefix("**Slug:**"))
        .filter_map(backticked_cluster_slug)
        // The ledger's own template declares `cluster/<slug>`; a placeholder is not a class.
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c == '-'))
        .collect()
}

/// [`valid_slugs`] over caller-supplied text, for fixture-driven tests.
fn valid_slugs_from(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter_map(|l| l.strip_prefix("**Slug:**"))
        .filter_map(backticked_cluster_slug)
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c == '-'))
        .collect()
}

/// The YAML frontmatter block of a markdown file, without its `---` fences.
///
/// Returns `None` when the file has no frontmatter at all, which for a bug file is
/// itself a defect — reported as `Missing` rather than skipped.
fn frontmatter(content: &str) -> Option<&str> {
    let rest = content.strip_prefix("---\n")?;
    let end = rest.find("\n---")?;
    Some(&rest[..end])
}

/// Every `cluster/` tag declared in a frontmatter block.
///
/// Reads both YAML forms, because the corpus uses both — a block sequence under
/// `tags:` and an inline flow list. Reading only one silently under-reports. The
/// split between the two forms moves with every filing, so do not restate a
/// snapshot count in this comment — a prior version cited one, and neither the
/// live nor the archived corpus reproduced it days later.
fn cluster_tags(fm: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_block = false;
    for line in fm.lines() {
        if let Some(rest) = line.strip_prefix("tags:") {
            let rest = rest.trim();
            if let Some(inner) = rest.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
                out.extend(
                    inner
                        .split(',')
                        .map(|t| t.trim().trim_matches(['"', '\'']).to_owned()),
                );
            } else {
                in_block = rest.is_empty();
            }
            continue;
        }
        if in_block {
            match line
                .strip_prefix('-')
                .or_else(|| line.trim_start().strip_prefix("- "))
            {
                Some(item) => out.push(item.trim().trim_matches(['"', '\'']).to_owned()),
                // A non-item line ends the block; a later key is not a tag.
                None => in_block = false,
            }
        }
    }
    out.into_iter()
        .filter_map(|t| t.strip_prefix("cluster/").map(str::to_owned))
        .collect()
}

/// Judge one bug file's frontmatter against the ledger's closed set.
fn verdict(content: &str, valid: &BTreeSet<String>) -> Verdict {
    let tags = frontmatter(content).map(cluster_tags).unwrap_or_default();
    match tags.len() {
        0 => Verdict::Missing,
        1 => {
            let slug = tags.into_iter().next().expect("len checked");
            if valid.contains(&slug) {
                Verdict::Ok(slug)
            } else {
                Verdict::Unknown(slug)
            }
        }
        _ => Verdict::Multiple(tags),
    }
}

/// Deduplicated path lines from `git ls-files` stdout.
///
/// `git ls-files` reports index ENTRIES, not files: while a merge holds an unresolved conflict the
/// unmerged path is listed once per stage (1/2/3), so one bug file arrives three times. Both
/// populations below document themselves as FILES, and [`actual_counts`] turns one of them into a
/// per-class tally — so a single conflicted file under `docs/issues/` trebles a class's count and
/// reds the counts gate with a number that is unreproducible once the merge resolves.
///
/// Sorted, so callers get a deterministic order rather than the index's. The sibling site in
/// `tests/result_caps.rs` (`tracked_rs_paths`) carries this same guard for its own population —
/// per-site coverage is required because a kill at one call site says nothing about the others.
fn dedup_ls_files(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Tracked bug files directly under `docs/issues/` — never `archive/`, never untracked.
///
/// Depth is filtered here rather than in the pathspec: `git ls-files 'docs/issues/*.md'`
/// matches across `/` and returns the whole archive (529 paths, measured 2026-08-31).
///
/// Paths arrive through [`dedup_ls_files`] because `git ls-files` lists an unmerged path once per
/// index stage; that helper says what a duplicate costs each caller.
fn tracked_open_bug_files() -> Vec<String> {
    let out = Command::new("git")
        .args(["ls-files", "docs/issues"])
        .current_dir(repo_root())
        .output()
        .expect("git ls-files failed to run — this gate needs a git checkout");
    assert!(
        out.status.success(),
        "git ls-files exited {:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    dedup_ls_files(&String::from_utf8_lossy(&out.stdout))
        .into_iter()
        .filter(|p| {
            p.strip_prefix("docs/issues/").is_some_and(|rest| {
                !rest.contains('/') && rest.ends_with(".md") && rest != "_TEMPLATE.md"
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The gate
// ---------------------------------------------------------------------------

#[test]
fn every_open_bug_file_declares_one_known_defect_class() {
    let valid = valid_slugs();
    let mut found = Vec::new();
    for rel in tracked_open_bug_files() {
        let path = repo_root().join(&rel);
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        match verdict(&content, &valid) {
            Verdict::Ok(_) => {}
            Verdict::Missing => found.push(format!("{rel} — no cluster/ tag")),
            Verdict::Multiple(t) => found.push(format!("{rel} — {} cluster/ tags: {t:?}", t.len())),
            Verdict::Unknown(s) => found.push(format!("{rel} — unknown slug: cluster/{s}")),
        }
    }
    assert!(
        found.is_empty(),
        "open bug files with a bad defect-class declaration:\n  {}\n\n\
         Every bug carries exactly one `cluster/<slug>` tag from the closed set in {LEDGER}. \
         Write it THROUGH THE CATALOG — `doc(action=\"update\", id=…, patch={{tags:[…]}})` \
         or `codescout artifact update <id> --tags …` — because a direct frontmatter edit does \
         not reach the catalog (BL-48), leaving the tag on disk and invisible to every `find`. \
         If no existing class fits, add one to the ledger rather than forcing a fit: a wrong \
         class corrupts the counts that promotion reads.",
        found.join("\n  ")
    );
}

// ---------------------------------------------------------------------------
// Guards on the gate itself — a check that cannot fail is not a check
// ---------------------------------------------------------------------------

/// The scan must be able to return each verdict, or the gate is decoration.
#[test]
fn the_cluster_scan_discriminates() {
    let valid: BTreeSet<String> = ["alpha", "beta"].iter().map(|s| s.to_string()).collect();
    let doc = |tags: &str| format!("---\nkind: bug\n{tags}\n---\n\n# t\n");

    let one = doc("tags:\n- cluster/alpha\n- unrelated");
    assert_eq!(verdict(&one, &valid), Verdict::Ok("alpha".into()));

    let none = doc("tags:\n- unrelated");
    assert_eq!(verdict(&none, &valid), Verdict::Missing);

    let two = doc("tags:\n- cluster/alpha\n- cluster/beta");
    assert_eq!(
        verdict(&two, &valid),
        Verdict::Multiple(vec!["alpha".into(), "beta".into()])
    );

    let bogus = doc("tags:\n- cluster/gamma");
    assert_eq!(verdict(&bogus, &valid), Verdict::Unknown("gamma".into()));

    // No frontmatter at all is Missing, not a silent skip.
    assert_eq!(verdict("# just a body\n", &valid), Verdict::Missing);
}

/// Both YAML tag styles must be read: the corpus uses both, in a split that moves
/// with every filing (see `cluster_tags`'s doc comment — do not restate a count here).
///
/// Reading only the block form would report every flow-style file as untagged;
/// reading only the inline form would report every block-style file as untagged.
/// Either way the gate fires on files that are fine.
#[test]
fn both_yaml_tag_styles_are_read() {
    let valid: BTreeSet<String> = ["alpha"].iter().map(|s| s.to_string()).collect();

    let block = "---\nkind: bug\ntags:\n- cluster/alpha\n- x\n---\n\n# t\n";
    let inline = "---\nkind: bug\ntags: [cluster/alpha, x]\n---\n\n# t\n";
    assert_eq!(verdict(block, &valid), Verdict::Ok("alpha".into()));
    assert_eq!(verdict(inline, &valid), Verdict::Ok("alpha".into()));
}

/// A slug written in PROSE is not a declaration.
///
/// Measured 2026-08-31: a `grep -rho "cluster/[a-z-]*" docs/issues/` over this corpus
/// returned two slugs that do not exist — `cluster/blast` and a bare `cluster/` — picked
/// up from a tool log and from a bug file discussing the convention. A grep-based gate
/// would have reported both as real classes.
#[test]
fn a_cluster_slug_in_prose_is_not_a_declaration() {
    let valid: BTreeSet<String> = ["alpha"].iter().map(|s| s.to_string()).collect();
    let doc =
        "---\nkind: bug\ntags:\n- unrelated\n---\n\n# t\n\nSee cluster/alpha for the class.\n";
    assert_eq!(verdict(doc, &valid), Verdict::Missing);
}

/// The ledger's own template declares `cluster/<slug>`; a placeholder is not a class.
///
/// Without the shape filter the valid set gains `<slug>`, and a file tagged with the
/// literal placeholder would pass the gate.
#[test]
fn the_slug_set_excludes_the_template_placeholder() {
    let slugs = valid_slugs();
    assert!(
        !slugs.contains("<slug>"),
        "the template placeholder leaked into the valid slug set"
    );
    assert!(
        slugs.contains("blast-radius-exceeds-visibility"),
        "expected a known class in the slug set; got {slugs:?}"
    );
    assert!(
        slugs.len() >= 5,
        "only {} slugs parsed from {LEDGER} — the declaration format changed and the \
         unknown-slug check is now vacuous",
        slugs.len()
    );
}

/// The scan must actually reach files.
///
/// A wrong `CARGO_MANIFEST_DIR` join, a git failure, or a too-strict path filter would
/// make the gate pass over an empty list — indistinguishable from a clean corpus.
#[test]
fn the_scan_actually_reads_files() {
    let files = tracked_open_bug_files();
    assert!(
        files.len() > 10,
        "expected docs/issues/ to hold many tracked bug files; found {} — the scan is \
         looking in the wrong place",
        files.len()
    );
    assert!(
        files.iter().all(|f| !f.contains("/archive/")),
        "archive files leaked into the open-corpus scan; 416 of them legitimately carry \
         no tag and would red this gate"
    );
    assert!(
        files.iter().all(|f| !f.ends_with("_TEMPLATE.md")),
        "the bug template is not a bug and must not be gated"
    );
}

// ---------------------------------------------------------------------------
// The Index table: which classes have a row, and that no row stores a count.
//
// Until 2026-09-02 this section checked an `n` column against the corpus it summarised. The
// column is gone — counts are derived (`scripts/probe-cluster-census.py`) — so the parsers here
// serve two opposite questions: `parse_index_rows` asks whether the table is still being read at
// all, and `parse_index_counts` exists so `no_index_row_stores_a_count` can assert it comes back
// empty. One parser cannot serve both, because the emptiness that is a PASS for one is the
// failure mode of the other.
// ---------------------------------------------------------------------------

/// Every tracked bug file — open corpus **and** archive — as of the git **index**.
///
/// Deliberately wider than [`tracked_open_bug_files`]; see the module header for why the two
/// populations must stay separate.
///
/// Paths arrive through [`dedup_ls_files`]: this is the population [`actual_counts`] counts, so a
/// duplicated index entry here is a wrong number rather than a repeated line.
fn tracked_all_bug_files_at(repo: &std::path::Path) -> Vec<String> {
    let out = Command::new("git")
        .args(["ls-files", "docs/issues"])
        .current_dir(repo)
        .output()
        .expect("git ls-files failed to run — this gate needs a git checkout");
    assert!(
        out.status.success(),
        "git ls-files exited {:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    dedup_ls_files(&String::from_utf8_lossy(&out.stdout))
        .into_iter()
        .filter(|p| p.ends_with(".md") && !p.ends_with("_TEMPLATE.md"))
        .collect()
}

fn tracked_all_bug_files() -> Vec<String> {
    tracked_all_bug_files_at(&repo_root())
}

/// One file at three index stages is one file.
///
/// The fixture is the shape `git ls-files docs/issues` returns while a merge holds one unresolved
/// conflict — the state this repo's own 2026-09-09 merge rounds were in when the sibling defect
/// in `tests/result_caps.rs` was found.
#[test]
fn ls_files_index_stages_collapse_to_one_path_per_file() {
    // The THREE repetitions are load-bearing. With a single copy this fixture passes against a
    // helper that deduplicates nothing, and the test stops discriminating without failing.
    let stdout = "docs/issues/aa-open.md\n\
                  docs/issues/conflicted.md\n\
                  docs/issues/conflicted.md\n\
                  docs/issues/conflicted.md\n\
                  docs/issues/archive/old.md\n";

    assert_eq!(
        dedup_ls_files(stdout),
        vec![
            "docs/issues/aa-open.md".to_owned(),
            "docs/issues/archive/old.md".to_owned(),
            "docs/issues/conflicted.md".to_owned(),
        ],
        "three index stages of one path must collapse to one file, in sorted order"
    );

    // The number is the point, not the list: `actual_counts` consumes this population as a
    // per-class tally, so five entries must answer three.
    assert_eq!(
        dedup_ls_files(stdout).len(),
        3,
        "five index entries are three files; a per-class count over the un-deduplicated form \
         would report a class 3x its real size for as long as the conflict is unresolved"
    );
}

/// Whether `line` is an Index row: its first cell is the class id, `| IC-3 |`, or the same id behind
/// a link, `| [[ic-3-<slug>:IC-3]] |`, which is how `cutover export` leaves it. Both are one row.
///
/// Mirrored by `is_index_row` in `scripts/pre-commit-ledger-counts.py`.
fn is_index_row(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("| ") else {
        return false;
    };
    let first = rest.split('|').next().unwrap_or_default().trim();
    if first.starts_with("IC-") {
        return true;
    }
    first
        .strip_prefix("[[")
        .and_then(|l| l.strip_suffix("]]"))
        .and_then(|l| l.rsplit(':').next())
        .is_some_and(|label| label.starts_with("IC-"))
}

#[test]
fn an_index_row_may_carry_its_class_id_behind_a_link() {
    assert!(is_index_row("| IC-3 | a | `s` | x |"));
    assert!(is_index_row("| [[ic-3-some-slug:IC-3]] | a | `s` | x |"));
    assert!(!is_index_row("| `IC-3` | a |"));
    assert!(!is_index_row("| [[ic-3-some-slug]] | a |"));
    assert!(!is_index_row("| field | `IC-3` |"));
    assert!(!is_index_row("IC-3 | a"));
}

/// `slug -> n`, parsed from the ledger's Index table.
///
/// A row is ``| IC-N | <class> | `<slug>` | <n> | <promotes to> | <mechanism> |``. The count is
/// read from the cell **immediately after** the slug cell, never "the first number in the row":
/// the mechanism column carries digits of its own (`**10 share one layer**`), so a
/// scan-for-a-number parser would return a plausible wrong value rather than failing.
///
/// Pure over `text` so [`the_index_count_parser_discriminates`] can feed it a table whose right
/// answers are known — a parser that only ever runs against the live file cannot be shown to
/// read the right cell.
fn parse_index_counts(text: &str, valid: &BTreeSet<String>) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for line in text.lines() {
        if !is_index_row(line) {
            continue;
        }
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        for (i, cell) in cells.iter().enumerate() {
            let Some(inner) = cell.strip_prefix('`').and_then(|c| c.strip_suffix('`')) else {
                continue;
            };
            if !valid.contains(inner) {
                continue;
            }
            // A row whose count cell does not parse is left ABSENT rather than defaulted to 0:
            // `every_declared_class_has_an_index_row` then reports it, where a 0 would silently
            // become a real comparison against a number nobody wrote.
            if let Some(n) = cells.get(i + 1).and_then(|c| c.parse::<usize>().ok()) {
                out.insert(inner.to_owned(), n);
            }
            break;
        }
    }
    out
}

/// Which slugs have an Index row at all — the count-free twin of [`parse_index_counts`].
///
/// [`every_declared_class_has_an_index_row`] used to prove row presence *via* a parseable count,
/// which stopped being possible when the `n` column was removed on 2026-09-02. Presence and
/// storedness are now separate questions asked by separate parsers: this one answers "is the
/// table still being read", [`parse_index_counts`] answers "did a count come back", and
/// [`no_index_row_stores_a_count`] wants that second answer to be empty. One parser cannot
/// serve both, because the emptiness that is a PASS for one is the failure mode of the other.
fn parse_index_rows(text: &str, valid: &BTreeSet<String>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in text.lines() {
        if !is_index_row(line) {
            continue;
        }
        for cell in line.split('|').map(str::trim) {
            let Some(inner) = cell.strip_prefix('`').and_then(|c| c.strip_suffix('`')) else {
                continue;
            };
            if valid.contains(inner) {
                out.insert(inner.to_owned());
                break;
            }
        }
    }
    out
}

/// Slugs in `valid` with no matching row in `rows`, except the sanctioned `unclassified`
/// escape hatch — see [`every_declared_class_has_an_index_row`]'s doc comment for why it is
/// exempt. Pulled out of that test so [`missing_index_rows_exempts_only_unclassified`] can run
/// the SAME filter the live gate runs, rather than a second copy that could drift from it.
fn missing_index_rows(valid: &BTreeSet<String>, rows: &BTreeSet<String>) -> Vec<String> {
    valid
        .iter()
        .filter(|s| s.as_str() != "unclassified" && !rows.contains(*s))
        .cloned()
        .collect()
}

/// Every **bare** `n=<N>` in a field's tail; an `n=` inside any backtick span is skipped.
///
/// **The backtick is the escape, and it is now the ONLY signal separating a live claim from a
/// quotation.** The ledger's house style preserves superseded figures with their derivation
/// rather than overwriting them, so `**Promotes to:**` legitimately carries sentences like
/// *"the archive backfill took it from `n=2` to `n=27`"*. Position cannot discriminate there —
/// two entries OPEN the field with a historical citation — so a first-`n=`-wins rule reddens
/// two correct fields. `89697a15` backticked the corpus's historical quotes, which is the
/// disambiguator `IC-6` says a parser over a namespace owes.
///
/// **Counted with its unit, because two readings differ by one.** Eleven backticked `n=`
/// occurrences under the SPAN reading, of which ten disagree with their class's count and would
/// be flagged if bare; the eleventh quotes a figure that happens to equal today's. A tight-token
/// count (`` `n=N` `` only) gives **ten**, because one occurrence is `` `n=1 taggable` `` — a
/// backticked PHRASE. That phrase is corpus evidence for the span rule below: the house style
/// already wraps prose, and it worked under adjacency only because its `n=` happened to sit
/// first inside the span.
///
/// This replaced a positional rule rather than joining it. Measured over all 22 `**Members:**`
/// lines, independently by two sessions: exactly one bare `n=` per line, equal to the positional
/// answer, and no line opens with a backticked quote — so the delimiter is strictly safer than
/// position, not merely simpler.
///
/// **The escape is SPAN-based, not adjacency-based, and that distinction was a shipped bug.**
/// The first version tested only the byte before `n=`, so a tight `` `n=16` `` was skipped while
/// an `n=` inside a backticked *phrase* — `` `took it from n=99 to n=98` `` — came back as two
/// live claims. Found by `codescout-3e` testing the shipped parser, not by review. It failed
/// loud (a false drift report, never a missed defect) and the corpus was clean because
/// `89697a15` made every quote tight, so nothing would have surfaced it. The reason to fix
/// rather than document: the rule a reader carries is *"backticked means quoted"*, and the
/// natural way to quote a superseded line is to wrap the LINE — so the remembered rule was
/// broader than the code, which is `IC-14` inside the gate that polices `IC-14`.
///
/// `n≥` is deliberately not matched: it appears in the ledger's prose as the *promotion
/// threshold*, never as a class count, so checking it against the corpus would report drift on
/// a sentence stating a rule.
fn bare_n_values(rest: &str) -> Vec<usize> {
    // Complete backtick PAIRS only. A dangling backtick opens nothing, so everything after it
    // stays CHECKED — the failure direction matters more than the edge case, and a false drift
    // report is loud where a skipped live claim would be silent.
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut open: Option<usize> = None;
    for (i, &byte) in rest.as_bytes().iter().enumerate() {
        if byte == b'`' {
            match open.take() {
                Some(start) => spans.push((start, i)),
                None => open = Some(i),
            }
        }
    }

    let mut out = Vec::new();
    let mut i = 0;
    while let Some(at) = rest[i..].find("n=") {
        let start = i + at;
        let quoted = spans.iter().any(|&(a, b)| a < start && start < b);
        let digits: String = rest[start + 2..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if !quoted {
            if let Ok(n) = digits.parse::<usize>() {
                out.push(n);
            }
        }
        i = start + 2;
    }
    out
}

/// Every bare `n=<N>` in a class's judgement fields, keyed to that class.
///
/// **Why this is a second parser and not a widening of [`parse_index_counts`].** The Index cell
/// and the prose that restates it are different assertions about the same quantity, published in
/// different places, and they drift independently: measured 2026-09-01, the cells were gated from
/// 14:27 while four judgement fields kept reasoning from superseded counts until a peer swept
/// them by hand (`0c5bab41`). The gated number was not the one a reader acts on.
///
/// Both fields are read. `**Members:**` states the count; `**Promotes to:**` *reasons* from it,
/// and is where the four measured drifts actually did their damage.
///
/// The slug is taken from the section's own `**Slug:**` line and RESET at every `## IC-`
/// heading. That reset is the only clearing mechanism — a slug now spans two fields, so it is
/// not consumed on use — which makes a section that states a count while declaring no slug the
/// shape to guard: without the reset its count is filed under whichever class was last seen.
/// Pure over `text` so [`the_bare_n_claim_parser_discriminates`] can feed it a ledger whose
/// right answers are known.
fn parse_bare_n_claims(text: &str, valid: &BTreeSet<String>) -> Vec<(String, String, usize)> {
    const FIELDS: [(&str, &str); 2] = [
        ("**Members:**", "Members"),
        ("**Promotes to:**", "Promotes to"),
    ];
    let mut out = Vec::new();
    let mut slug: Option<String> = None;
    for line in text.lines() {
        if line.starts_with("## IC-") {
            slug = None;
        } else if let Some(rest) = line.strip_prefix("**Slug:**") {
            slug = backticked_cluster_slug(rest).filter(|s| valid.contains(s));
        } else if let Some(s) = slug.clone() {
            for (prefix, label) in FIELDS {
                if let Some(rest) = line.strip_prefix(prefix) {
                    out.extend(
                        bare_n_values(rest)
                            .into_iter()
                            .map(|n| (s.clone(), label.to_owned(), n)),
                    );
                }
            }
        }
    }
    out.sort();
    out
}

/// [`parse_bare_n_claims`] over the live ledger.
fn bare_n_claims(valid: &BTreeSet<String>) -> Vec<(String, String, usize)> {
    let text = ledger_text();
    parse_bare_n_claims(&text, valid)
}

/// [`parse_index_counts`] over the live ledger.
fn declared_counts(valid: &BTreeSet<String>) -> BTreeMap<String, usize> {
    let text = ledger_text();
    parse_index_counts(&text, valid)
}

/// The corpus side: how many bug files actually carry each slug — read from the git
/// **index**, not the working tree.
///
/// **Why the index.** This is the exact site
/// `docs/issues/archive/2026-09-01-cluster-count-gate-lists-the-index-but-reads-the-worktree.md`
/// named: the file *list* below was already index-scoped (`tracked_all_bug_files`), but each
/// file's *content* used to come from `std::fs::read_to_string` — the working tree — so a
/// peer's in-flight write to a tagged file (mid-`artifact(action="move")`, or any write that
/// briefly leaves the file absent or partially written) moved this count independently of
/// what was actually committed. Reading every file's content from the index in one
/// `git cat-file --batch` call ([`read_index_blobs`]) fixes both halves at once: population
/// and content now come from the same world, and that world is the one a peer's uncommitted
/// edit cannot touch.
///
/// Seeded with every valid slug at 0, so a class with no members is compared against its row
/// rather than dropping out of the comparison — `IC-12` is legitimately 0 and its row must still
/// be checked.
fn actual_counts_at(repo: &std::path::Path, valid: &BTreeSet<String>) -> BTreeMap<String, usize> {
    let mut out: BTreeMap<String, usize> = valid.iter().map(|s| (s.clone(), 0)).collect();
    let paths = tracked_all_bug_files_at(repo);
    let blobs = read_index_blobs(repo, &paths);
    for rel in &paths {
        let Some(content) = blobs.get(rel) else {
            continue;
        };
        let Some(fm) = frontmatter(content) else {
            continue;
        };
        for tag in cluster_tags(fm) {
            if let Some(c) = out.get_mut(&tag) {
                *c += 1;
            }
        }
    }
    out
}

fn actual_counts(valid: &BTreeSet<String>) -> BTreeMap<String, usize> {
    actual_counts_at(&repo_root(), valid)
}

/// Build a throwaway git repo under `dir`, with `user.email`/`user.name` set so `git commit`
/// does not need a global config. Every git call in this fixture is expected to succeed —
/// this is test setup, not the thing under test, so a failure here panics loudly rather than
/// being folded into the assertions below.
fn init_fixture_repo(dir: &std::path::Path) {
    for args in [
        vec!["init", "-q"],
        vec!["config", "user.email", "t@t"],
        vec!["config", "user.name", "t"],
    ] {
        let out = Command::new("git")
            .args(&args)
            .current_dir(dir)
            .output()
            .unwrap_or_else(|e| panic!("git {args:?} failed to run: {e}"));
        assert!(
            out.status.success(),
            "git {args:?} exited {:?}: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

fn git_commit_all(dir: &std::path::Path, message: &str) {
    for args in [vec!["add", "-A"], vec!["commit", "-q", "-m", message]] {
        let out = Command::new("git")
            .args(&args)
            .current_dir(dir)
            .output()
            .unwrap_or_else(|e| panic!("git {args:?} failed to run: {e}"));
        assert!(
            out.status.success(),
            "git {args:?} exited {:?}: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

fn git_stage_all(dir: &std::path::Path) {
    let out = Command::new("git")
        .args(["add", "-A"])
        .current_dir(dir)
        .output()
        .expect("git add -A failed to run");
    assert!(
        out.status.success(),
        "git add -A exited {:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Positive control for `docs/issues/archive/2026-09-01-cluster-count-gate-lists-the-index-but-reads-the-worktree.md`:
/// [`actual_counts_at`] must report the INDEX value, not the working tree, when the two
/// deliberately disagree.
///
/// Seeds a real git repo (a synthetic fixture, not this checkout — several sessions share
/// this one, so a test that dirtied it would be exactly the hazard under test) with one bug
/// file tagged `cluster/demo-slug`, commits it, then edits the WORKTREE copy to drop the tag
/// without staging the edit. `git status` on this fixture would show the file modified; the
/// index still holds the tagged version.
///
/// Three assertions, not one, because a single "reads 1" could pass by accident if the
/// function secretly read the worktree and the edit below were a no-op:
/// 1. Before any edit, both worlds agree — 1.
/// 2. After the unstaged worktree edit strips the tag, `actual_counts_at` still reports 1 —
///    it is reading the index, and a `std::fs::read_to_string` re-derivation of the same path
///    confirms the worktree itself now disagrees (0), so this is a real divergence and not a
///    stale assumption about what the edit does.
/// 3. Staging (not committing) the strip brings the index's own count down to 0 — proving the
///    function tracks the INDEX specifically (git's staging area), not last-commit HEAD.
#[test]
fn actual_counts_reads_the_index_not_the_worktree() {
    let tmp = tempfile::tempdir().expect("failed to create a temp dir for the fixture repo");
    let repo = tmp.path();
    std::fs::create_dir_all(repo.join("docs/issues")).expect("mkdir docs/issues");
    init_fixture_repo(repo);

    let tagged =
        "---\nid: demo\nkind: bug\nstatus: open\ntags:\n- cluster/demo-slug\n---\n\n# demo\n";
    let untagged = "---\nid: demo\nkind: bug\nstatus: open\ntags: []\n---\n\n# demo\n";
    let bug_path = repo.join("docs/issues/demo.md");
    std::fs::write(&bug_path, tagged).expect("write fixture bug file");
    git_commit_all(repo, "seed: one tagged bug file");

    let valid: BTreeSet<String> = ["demo-slug".to_string()].into_iter().collect();

    // 1. Freshly committed: both worlds agree.
    assert_eq!(
        actual_counts_at(repo, &valid).get("demo-slug").copied(),
        Some(1),
        "sanity: the freshly-committed fixture must start at 1"
    );

    // 2. Dirty the WORKTREE only — no `git add`.
    std::fs::write(&bug_path, untagged).expect("strip the tag on disk, unstaged");
    let worktree_now = std::fs::read_to_string(&bug_path).expect("re-read the worktree copy");
    assert!(
        !worktree_now.contains("cluster/demo-slug"),
        "the fixture edit must actually remove the tag from the worktree copy, \
         or this test proves nothing about a real divergence"
    );
    assert_eq!(
        actual_counts_at(repo, &valid).get("demo-slug").copied(),
        Some(1),
        "actual_counts_at must still report the INDEX value (1) while the untracked worktree \
         edit disagrees (0) — reporting 0 here means it regressed to reading the working tree"
    );

    // 3. Stage the strip (still uncommitted) — the INDEX itself now disagrees with HEAD.
    git_stage_all(repo);
    assert_eq!(
        actual_counts_at(repo, &valid).get("demo-slug").copied(),
        Some(0),
        "once the strip is staged, actual_counts_at must follow the INDEX down to 0 — \
         still reading 1 here would mean it is reading HEAD, not the index"
    );
}

/// Companion control for [`actual_counts_reads_the_index_not_the_worktree`], over
/// [`ledger_text_at`] instead of the bug-file corpus — the bug this guards named
/// `declared_counts` (which is `parse_index_counts` over `ledger_text()`) as the other worktree
/// read in the same comparison, and `ledger_text_at` is what both `declared_counts` and
/// `bare_n_claims` now share.
#[test]
fn ledger_text_at_reads_the_index_not_the_worktree() {
    let tmp = tempfile::tempdir().expect("failed to create a temp dir for the fixture repo");
    let repo = tmp.path();
    std::fs::create_dir_all(repo.join(LEDGER_DIR)).expect("mkdir issue-clusters dir");
    init_fixture_repo(repo);

    std::fs::write(repo.join(LEDGER), "# Issue clusters\n\ncommitted marker\n")
        .expect("write fixture ledger");
    std::fs::write(
        repo.join(LEDGER_DIR).join("IC-1-demo.md"),
        "## IC-1 — demo\n\n**Slug:** `cluster/demo-slug`\n",
    )
    .expect("write fixture class file");
    git_commit_all(repo, "seed: ledger + one class file");

    assert!(
        ledger_text_at(repo).contains("committed marker"),
        "sanity: the freshly-committed fixture ledger must be readable"
    );

    // Dirty the ledger on disk only — no `git add` — with a *different* marker.
    std::fs::write(
        repo.join(LEDGER),
        "# Issue clusters\n\nUNSTAGED edit — must not be visible\n",
    )
    .expect("dirty the ledger on disk, unstaged");
    let worktree_now =
        std::fs::read_to_string(repo.join(LEDGER)).expect("re-read the worktree ledger copy");
    assert!(
        worktree_now.contains("UNSTAGED edit"),
        "the fixture edit must actually reach the worktree copy, or this test proves nothing"
    );

    let seen = ledger_text_at(repo);
    assert!(
        seen.contains("committed marker"),
        "ledger_text_at must still report the INDEX content (still carrying the committed \
         marker) while the unstaged worktree edit disagrees"
    );
    assert!(
        !seen.contains("UNSTAGED edit"),
        "ledger_text_at must not see the unstaged worktree edit at all"
    );
}

/// Every `n` in the ledger's Index table equals the class's real membership.
///
/// The counts are a decision input, not decoration: a class clearing n≥3 across ≥2 subsystems is
/// what promotes it into a rule, and `IC-10` crossed exactly that line on 2026-09-01. A stale
/// cell is a wrong input to a live decision.
///
/// This is a gate rather than a documented habit because the cells go stale by **concurrency**,
/// not by neglect. Measured 2026-09-01: three separate hand re-derivations were invalidated
/// inside one session by peer sessions filing bugs into the same checkout, so a sweep's own
/// result is falsified by the next commit and no amount of care holds it
/// (`cluster-promotion-session-log:F-4`).
/// Both ledger parsers agree with the hook script on shapes the live corpus does not contain.
///
/// [`the_hook_script_agrees_on_the_cluster_parsers`] compares the two derivations over the **live**
/// ledger, and that corpus is not adversarial: every real section declares a `**Slug:**` before
/// its fields, and every historical quote is already backticked. Measured — deleting the
/// section-boundary reset, or the backtick check, from either language leaves the corpus-driven
/// comparison green. This feeds both implementations the same adversarial fixture instead.
///
/// The fixture is [`the_bare_n_claim_parser_discriminates`]'s, deliberately: the Rust parser is
/// pinned against known answers there, so agreeing with it here pins the Python to the same
/// answers rather than merely to whatever Rust currently does.
///
/// Mutation that must kill this: drop the `## IC-` reset, the backtick check, or the
/// `**Promotes to:**` field, from the PYTHON side.
#[test]
fn the_ledger_parsers_agree_on_a_fixture() {
    let ledger = "\
## IC-1 — first
**Slug:** `cluster/alpha`
| IC-1 | first | `alpha` | 7 | not yet — **10 share one layer** | none yet |
**Members:** `filter={...}` — n=7, 2026-09-01. The backfill took it from `n=2` to `n=27`.
**Promotes to:** `not yet` — n=7, below the bar. This field read `n=4` until today.\n\
**Promotes to:** `not yet` — n=7 again. `The backfill took it from n=98 to n=99` overnight.

## IC-2 — declares a slug but states no count
**Slug:** `cluster/beta`
**Claim:** something.

## IC-3 — states a count but declares no slug
**Members:** `filter={...}` — n=99, by query.

## IC-4 — fourth
**Slug:** `cluster/gamma`
| IC-4 | fourth | `gamma` | 2 | not yet | none yet |
**Members:** `filter={...}` — n=2, by query.
**Promotes to:** A stray ` backtick opens here, and a stale n=42 follows it.
";

    let mut child = Command::new("python3")
        .args(["scripts/pre-commit-ledger-counts.py", "--fixture-ledger"])
        .current_dir(repo_root())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("python3 failed to spawn");
    child
        .stdin
        .take()
        .expect("stdin piped")
        .write_all(ledger.as_bytes())
        .expect("write fixture");
    let out = child.wait_with_output().expect("hook script failed");
    assert!(
        out.status.success(),
        "script exited {:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    let got: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("script must emit JSON");

    let valid = valid_slugs_from(ledger);

    let theirs_declared: BTreeMap<String, usize> =
        serde_json::from_value(got["declared"].clone()).expect("map of slug -> count");
    assert_eq!(
        parse_index_counts(ledger, &valid),
        theirs_declared,
        "`declared` disagrees on the adversarial fixture"
    );
    // Agreement is not enough here: both sides can agree on NOTHING. An Index row carries the BARE
    // slug while a `**Slug:**` declaration is `cluster/<slug>`, and a fixture row written with
    // the declaration's spelling is skipped by BOTH parsers, so `declared` came back `{}` from
    // each and the comparison above passed over an empty population. The Python
    // `parse_index_counts` was then covered by no test with a non-empty answer at all. Pinned to
    // KNOWN answers so that agreeing with Rust is also agreeing with the right cells: the IC-1 row
    // carries digits in its mechanism cell, which a parser reading the wrong cell turns into a
    // different number or an absent row.
    let known: BTreeMap<String, usize> = [("alpha".to_owned(), 7), ("gamma".to_owned(), 2)]
        .into_iter()
        .collect();
    assert_eq!(
        theirs_declared, known,
        "the script's `declared` is not the known answer for the fixture — if it is EMPTY the \
         fixture's Index rows no longer name a valid slug (rows carry the BARE slug, not \
         `cluster/<slug>`), and this test is comparing nothing to nothing"
    );

    let theirs_claimed: Vec<(String, String, usize)> =
        serde_json::from_value(got["claimed"].clone()).expect("list of [slug, field, n]");
    assert_eq!(
        parse_bare_n_claims(ledger, &valid),
        theirs_claimed,
        "`claimed` disagrees on the adversarial fixture — the live-corpus agreement test cannot \
         see this, because the corpus contains no section that consumes a slug it did not set \
         and no un-backticked historical quote.\n\
         Reproduce: printf '%s' \"<fixture>\" | python3 scripts/pre-commit-ledger-counts.py \
         --fixture-ledger"
    );

    // The fixture must actually exercise both traps, or this degrades into the live-corpus test.
    let claims = parse_bare_n_claims(ledger, &valid);
    assert!(
        !claims.iter().any(|(slug, _, _)| slug == "beta"),
        "fixture no longer reaches the section-boundary leak; the IC-2/IC-3 ORDER is load-bearing"
    );
    assert!(
        !claims.iter().any(|(_, _, n)| matches!(n, 27 | 4 | 98 | 99)),
        "fixture no longer reaches the backtick escape — a quoted n= is being read as a claim.\n\
         27 and 4 are checked because they appear ONLY inside backticks in this fixture. `n=2` \
         is deliberately NOT checked: it appears both as a quotation on IC-1 and as gamma's real \
         bare claim, so its presence proves nothing either way — a guard naming it fires on a \
         correct parser, which is what the first version of this assertion did.\n\
         98 and 99 sit inside a backticked PHRASE and cover the span-vs-adjacency distinction \
         specifically: they are the two an adjacency check lets through."
    );
}

/// The hook script reads BOTH YAML tag styles, like [`cluster_tags`] does.
///
/// Split from [`the_hook_script_agrees_on_the_cluster_parsers`] because that one runs against the live
/// corpus, and **corpus coverage of either arm is incidental**: it is whatever the day's filings
/// happen to contain, and nothing holds it at any value. This test feeds both styles as literal
/// fixtures over stdin, so it covers the inline arm unconditionally — the only form of coverage
/// that survives a corpus which moves.
///
/// Until 2026-09-14 this comment justified the split with a dated corpus snapshot instead, and
/// three records cite that wording. It was exact when written and its conclusion **inverted** 38
/// hours later. The reason above is a property rather than a measurement, so it cannot decay the
/// same way — `docs/trackers/claim-decay.md` DC-6.
///
/// The fixtures are [`both_yaml_tag_styles_are_read`]'s, deliberately: the two tests must
/// agree about what the corpus is allowed to contain, not merely each about itself.
///
/// Mutation that must kill this: drop either arm of the Python's `cluster_tags`.
#[test]
fn the_hook_script_agrees_on_both_yaml_tag_styles() {
    let block = "---\nkind: bug\ntags:\n- cluster/alpha\n- x\n---\n\n# t\n";
    let inline = "---\nkind: bug\ntags: [cluster/alpha, x]\n---\n\n# t\n";

    for (label, fixture) in [("block", block), ("inline", inline)] {
        let mut child = Command::new("python3")
            .args(["scripts/pre-commit-ledger-counts.py", "--fixture-tags"])
            .current_dir(repo_root())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("python3 failed to spawn");
        child
            .stdin
            .take()
            .expect("stdin piped")
            .write_all(fixture.as_bytes())
            .expect("write fixture");
        let out = child.wait_with_output().expect("hook script failed");
        assert!(out.status.success(), "{label}: script exited non-zero");

        let theirs: Vec<String> =
            serde_json::from_slice(&out.stdout).expect("script must emit a JSON list");
        let mine = cluster_tags(frontmatter(fixture).expect("fixture has frontmatter"));
        assert_eq!(
            mine, theirs,
            "{label} style: this gate and scripts/pre-commit-ledger-counts.py disagree about \
             which cluster tags a frontmatter block declares"
        );
    }
}

// ---------------------------------------------------------------------------
// The growth refusal must ROUTE, not just refuse
// ---------------------------------------------------------------------------

/// The refusal must name the file that DEFINES the class the bug joined.
///
/// Guards `docs/issues/archive/2026-09-08-the-cluster-refusal-names-a-field-not-a-file-and-the-index-confirms-it.md`.
/// The predicate was always right; the message said "the ledger", which stopped denoting one
/// file at the per-class split, and routed two sessions to the Index in one morning. Since
/// 2026-10-16 the refusal asks for a `## Class fit` in the bug file, and the class file is where
/// the author reads the class's definition, so the routing question is the same one. (This test
/// was named `..._names_the_file_holding_the_members_field` until then; archived records cite
/// it by that name.)
///
/// LOAD-BEARING, and it is why this asserts on the DIRECTORY and not on "a path": the refusal
/// already names `docs/conventions/gate-ordering.md` and
/// `docs/conventions/shared-checkout-commit-sequence.md` via `_emit_sequence_tail`. Measured
/// 2026-09-08 before the fix — the body named **zero** paths and the tail named **two**, so
/// `assert refusal names a path` passed with the routing defect fully present. Weaken this to
/// that and it stops discriminating while still reading like a guard.
///
/// The `unclassified` case is the CONTROL, not a second example. Without it the pair is
/// monotone under a change that makes every row name the class directory — which would be the
/// same defect inverted, since `cluster/unclassified` is defined in the Index file.
#[test]
fn the_growth_refusal_names_the_file_that_defines_the_class() {
    let mut child = Command::new("python3")
        .args([
            "scripts/pre-commit-ledger-counts.py",
            "--fixture-growth-refusal",
        ])
        .current_dir(repo_root())
        .stdin(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("python3 failed to spawn");
    child
        .stdin
        .take()
        .expect("stdin piped")
        .write_all(b"lazy-warmup-bills-the-first-caller\nunclassified\n")
        .expect("write fixture");
    let out = child.wait_with_output().expect("hook script failed");
    let text = String::from_utf8_lossy(&out.stderr);

    assert!(
        text.contains(
            "the class is defined in `docs/trackers/issue-clusters/IC-7-lazy-warmup-bills-the-first-caller.md`"
        ),
        "the refusal must name the per-class file that defines the class, not just say \
         \"the ledger\". Got:\n{text}"
    );
    assert!(
        text.contains("the class is defined in `docs/trackers/issue-clusters.md`"),
        "control: a slug with no per-class file must route to the Index, which really does \
         define `cluster/unclassified`. If this fails while the assertion above passes, every \
         slug is being sent to the class directory — the same misrouting, inverted. Got:\n{text}"
    );
    assert!(
        text.contains("docs/issues/2026-01-01-fixture-stem.md"),
        "the refusal must name the BUG FILE that needs the section, which is where the edit goes. \
         Got:\n{text}"
    );
}

/// A repo path must render POSIX on every platform, including Windows.
///
/// **This is the test the one above could not be.**
/// `the_growth_refusal_names_the_file_that_defines_the_class` asserts a hardcoded
/// POSIX form, so it is green on Linux and macOS and RED ON WINDOWS by construction: the
/// worktree branch of `class_files` rendered its `Path` objects with `str()`, i.e. with
/// the native separator. CI run `34221968837` on `579a2085` failed both Windows lanes on
/// exactly that assertion while all 13 POSIX lanes passed — the fix for one defect
/// shipping another, invisible to every gate its author could run.
///
/// **A platform-conditional defect needs a platform-independent discriminator, and no
/// assertion over real output is one.** `str(p)` and `p.as_posix()` are byte-identical
/// here, so a test reading actual `class_files` output is MONOTONE under the mutation:
/// it passes just as happily with the bug restored, which is § *Testing Discipline*'s
/// first law with the platform as the axis rather than the assertion's direction.
/// `--fixture-repo-path` closes it by pushing a `PureWindowsPath` through the same
/// renderer production calls — the foreign flavour without the foreign OS.
///
/// Mutation this kills: `_repo_path` returning `str(p)` rather than `p.as_posix()` —
/// which is precisely the code that shipped. Verified red on Linux, which is the whole
/// point of the fixture.
///
/// Neither cost is cosmetic. A backslash path cannot be pasted into `git` or `grep`, and
/// `audit_doc_refs` keys on backticked path-shaped tokens so it cannot resolve one —
/// while the refusal exists to hand a reader a greppable path. And `class_file_for`
/// takes its basename with `rsplit("/", 1)`, which does not split a backslash path at
/// all, leaving the whole path as the stem; that routing survived on the
/// `endswith("-{slug}")` fallback alone.
#[test]
fn a_repo_path_renders_posix_even_when_the_platform_flavour_is_windows() {
    let mut child = Command::new("python3")
        .args(["scripts/pre-commit-ledger-counts.py", "--fixture-repo-path"])
        .current_dir(repo_root())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("python3 failed to spawn");
    child
        .stdin
        .take()
        .expect("stdin piped")
        .write_all(b"docs/trackers/issue-clusters/IC-7-lazy-warmup-bills-the-first-caller.md\n")
        .expect("write fixture");
    let out = child.wait_with_output().expect("hook script failed");
    let text = String::from_utf8_lossy(&out.stdout);

    assert!(
        !text.contains('\\'),
        "a repo path must carry no backslash whatever the platform flavour — this is the \
         string a reader pastes into `git` or `grep`, and the one `audit_doc_refs` must \
         resolve. Got:\n{text}"
    );
    assert!(
        text.contains("docs/trackers/issue-clusters/IC-7-lazy-warmup-bills-the-first-caller.md"),
        "non-vacuity: the absence assertion above is satisfied by empty output, by a \
         crashed fixture, and by a renderer that drops the path entirely — all three are \
         backslash-free. The positive form is what makes the pair discriminate. Got:\n{text}"
    );
}

// ---------------------------------------------------------------------------
// `Mechanism status:` must carry a basis
// ---------------------------------------------------------------------------

/// The `**Mechanism status:**` bodies in the ledger, as `(entry id, body)`.
///
/// Pure over `text` so [`the_mechanism_basis_scan_discriminates`] can feed it entries whose
/// right answers are known — the live ledger has only the shapes it happens to contain today.
fn mechanism_statuses(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut id: Option<String> = None;
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            // The `## Template for new entries` block carries a specimen field. A worked
            // example teaching the syntax is not a declaration — the same rule
            // `**Valid:**` detection uses.
            continue;
        }
        if let Some(rest) = line.strip_prefix("## IC-") {
            id = rest
                .split_whitespace()
                .next()
                .map(|n| format!("IC-{}", n.trim_end_matches(|c: char| !c.is_ascii_digit())));
        } else if let Some(body) = line.strip_prefix("**Mechanism status:**") {
            if let Some(ic) = id.clone() {
                out.push((ic, body.trim().to_owned()));
            }
        }
    }
    out
}

/// A field is *unbasised* when it asserts a state and gives no way to check it.
///
/// **Length of what REMAINS after the verdict is stripped — the third formulation tonight,
/// and each earlier one was refuted by a measurement rather than a preference.**
///
/// 1. *Does it contain a path or a SHA* — rejected before shipping: it over-reported 14 of
///    22 and would have failed `IC-6` (which cites `edit_markdown` and `artifact(get)` by
///    name) and `IC-18` (which cites "the ADR above"). Real citations in forms no regex
///    enumerates.
/// 2. *Exact match against `"none yet" | "partial" | "designed" | "shipped" | "none"`* —
///    shipped, then caught by `codescout-3e54`: a word list is monotone under RENAMING, so a
///    bare `no mechanism yet` or `unbuilt` passes silently, and re-wording the ledger's own
///    `none yet` would have disarmed the gate rather than failed it.
/// 3. *Length of the whole field, threshold 40* — refuted by this file's own fixture, whose
///    `` `partial` — `src/thing.rs` does it. `` is a real basis in 35 characters.
///
/// **Why stripping first is what makes the word list safe here.** `VERDICTS` is used to
/// LOCATE a prefix, never to decide. An unknown verdict word simply is not stripped, the
/// remainder is then the whole field, and the length test still applies — so a novel bare
/// verdict is caught (`unbuilt` → 7) while a long field passes. The failure mode degrades
/// toward flagging rather than toward silence, which is the direction formulation 2 got
/// backwards.
///
/// **Threshold derived, not chosen.** Measured over all 22 `**Mechanism status:**` fields on
/// 2026-09-02: shortest remainder **67** characters (`IC-15`), next 119, longest 5835, none
/// under 20. Nearest cases either side of 20 are the fixture's 25 and a bare
/// `no mechanism yet` at 16 — so the margin is thin on the fixture side deliberately, that
/// fixture being minimal on purpose to prove the parser, and 47 characters on the corpus side.
///
/// **What it still cannot catch:** a LONG field that is nonetheless all verdict. Each
/// formulation dominated the last; none is complete.
fn is_unbasised(body: &str) -> bool {
    const VERDICTS: [&str; 6] = [
        "none yet", "not yet", "partial", "designed", "shipped", "none",
    ];
    let mut s = body.trim().trim_start_matches(['*', '`']).trim().to_owned();
    let low = s.to_ascii_lowercase();
    // Longest first: "none yet" must win over "none".
    let mut by_len = VERDICTS;
    by_len.sort_by_key(|v| std::cmp::Reverse(v.len()));
    for v in by_len {
        if low.starts_with(v) {
            s = s[v.len()..].to_owned();
            break;
        }
    }
    // Tolerate a parenthetical qualifier, e.g. `shipped (partial)`.
    if let Some(rest) = s.trim_start().strip_prefix('(') {
        if let Some((_, after)) = rest.split_once(')') {
            s = after.to_owned();
        }
    }
    let remainder = s
        .trim()
        .trim_start_matches(['*', '`', '.', '—', '–', '-'])
        .trim();
    remainder.chars().count() < 20
}

/// No `**Mechanism status:**` may be a bare verdict with no basis.
///
/// **Why this shape and not "is the claim true".** Nothing can gate the truth of a sentence
/// about the code. What a gate CAN require is that the sentence carry a route back to the
/// thing it describes, so a reader re-checks it in a minute instead of re-deriving it — which
/// is `CLAUDE.md` § *Observer Blindness*'s "ship the derivation rather than the value".
///
/// **Measured, and the reason this is not hypothetical.** Three fields were checked against
/// their code on 2026-09-01/02 and **three were wrong**: `IC-5` read `none yet` while
/// `scripts/build-windows.sh` had shipped a mechanism two hours after the field was written
/// AND explicitly refused the one the field proposed; `IC-4` read `none yet` while
/// `scripts/install-hooks.sh` had carried the check since its original fix, unrun by anything;
/// `IC-3`'s partition described 18 members against a corpus of 22. A bare `none yet` reads as
/// an established absence and was, in every case examined, an unexamined one.
///
/// The six that failed this gate when it was written were literally the nine characters
/// `none yet.` — no date, no candidate, no reason. They now say they have not been checked,
/// which is a weaker claim and a true one; the point is that "nobody has looked" and "there is
/// nothing to find" stop being the same sentence.
#[test]
fn no_mechanism_status_is_a_bare_verdict() {
    let text = ledger_text();
    let bare: Vec<String> = mechanism_statuses(&text)
        .into_iter()
        .filter(|(_, body)| is_unbasised(body))
        .map(|(ic, body)| format!("{ic} — `{body}`"))
        .collect();

    assert!(
        bare.is_empty(),
        "a `**Mechanism status:**` states a verdict and gives no basis:\n  {}\n\n\
         A bare verdict cannot be re-checked, so it is read as established. Measured on this \
         ledger: of three such fields checked against their code, three were wrong — two \
         claimed `none yet` over a mechanism that had already shipped, one of them over a \
         mechanism that explicitly REFUSED the remedy the field proposed.\n\n\
         Add whatever makes it checkable in one minute, not a paragraph:\n    \
         `shipped`/`partial`/`designed` -> name where (a path, a symbol, a SHA, a tool, an ADR)\n    \
         `none yet`                     -> say when it was last checked against the code, or \
         that it has not been\n\n\
         \"Not checked\" is a legitimate and useful answer. It is the difference between \
         nobody having looked and there being nothing to find, and this gate exists because \
         those two had the same nine characters.",
        bare.join("\n  ")
    );
}

/// The scan and the predicate must each return both answers, or the gate is decoration.
#[test]
fn the_mechanism_basis_scan_discriminates() {
    // The predicate: bare verdicts in the forms the corpus actually uses.
    assert!(is_unbasised("none yet."));
    assert!(is_unbasised("none yet"));
    assert!(is_unbasised("`partial`"));
    assert!(is_unbasised("**designed**".trim_matches('*')));
    // ...and anything carrying a basis, including citation forms no regex enumerates.
    assert!(!is_unbasised(
        "none yet — not checked against the code as of 2026-09-02"
    ));
    assert!(!is_unbasised(
        "`shipped (partial)` — `edit_markdown` gained an `occurrence` selector"
    ));
    assert!(!is_unbasised(
        "partial, covered in principle by the ADR above"
    ));

    // The scan: keyed to the right entry, and blind to the template's specimen field.
    let doc = "\
## IC-1 — a class
**Mechanism status:** none yet.

## IC-2 — another
**Mechanism status:** `partial` — `src/thing.rs` does it.

## Template for new entries

```markdown
## IC-N — <the class>
**Mechanism status:** none yet | designed | shipped (<what>)
```
";
    let found = mechanism_statuses(doc);
    assert_eq!(
        found.iter().map(|(i, _)| i.as_str()).collect::<Vec<_>>(),
        vec!["IC-1", "IC-2"],
        "the fenced template specimen must not be collected — it is a worked example, and \
         collecting it would make this gate permanently red on a file that is correct"
    );
    assert!(is_unbasised(&found[0].1));
    assert!(!is_unbasised(&found[1].1));

    // The synonyms formulation 2 let through. None of these is in `VERDICTS`, so nothing is
    // stripped and the whole string is measured — which is the graceful-degradation property.
    for bare in [
        "no mechanism yet",
        "nothing yet.",
        "unbuilt",
        "not built yet",
        "TBD",
    ] {
        assert!(
            is_unbasised(bare),
            "a bare verdict must be caught whatever its wording; the word-list version passed \
             {bare:?} silently, which is how a rename would have disarmed this gate"
        );
    }

    // And the other direction: a terse but REAL basis must survive. 25 characters of
    // remainder, which is the nearest passing case to the threshold and the reason the
    // whole-field length formulation was withdrawn.
    assert!(!is_unbasised("`partial` — `src/thing.rs` does it."));
    // A parenthetical qualifier must not be mistaken for the basis.
    assert!(
        is_unbasised("`shipped (partial)`"),
        "`(partial)` qualifies the verdict; it is not a way to check it"
    );
    assert!(!is_unbasised(
        "`shipped (partial)` — `scripts/build-windows.sh` prints the pinned wine version"
    ));
}

/// The known-answer input for [`the_hook_script_agrees_on_the_mechanism_basis_scan`].
///
/// Carries both halves of the rule, because they fail differently: ten `**Mechanism status:**`
/// fields the scan must find, and a **fenced template specimen it must not**. The live ledger has/// exactly one such specimen and it is already handled correctly, so the corpus can never show
/// the fence arm working — only this fixture can.
///
/// `IC-6`/`IC-7`/`IC-8` are the load-bearing rows. None of their wordings is in the verdict list,
/// so nothing is stripped and the whole field is measured — the graceful-degradation property
/// that a word-list formulation got backwards. Delete them and a rewrite to "match one of these
/// six words" looks correct here, passes, and goes silent the day someone rewords the ledger.
const MECHANISM_BASIS_FIXTURE: &str = "\
## IC-1 — bare, the form the corpus used
**Mechanism status:** none yet.

## IC-2 — a terse but real basis, 25 characters of remainder
**Mechanism status:** `partial` — `src/thing.rs` does it.

## IC-3 — the honest not-checked answer
**Mechanism status:** none yet — not checked against the code as of 2026-09-02

## IC-4 — a parenthetical qualifier is not a basis
**Mechanism status:** `shipped (partial)`

## IC-5 — same verdict, with a basis
**Mechanism status:** `shipped (partial)` — `scripts/build-windows.sh` prints the pinned wine version

## IC-6 — a synonym the word-list formulation let through
**Mechanism status:** unbuilt

## IC-7 — another
**Mechanism status:** TBD

## IC-8 — and another
**Mechanism status:** no mechanism yet

## IC-9 — a citation form no regex enumerates
**Mechanism status:** partial, covered in principle by the ADR above

## IC-10 — a LONG parenthetical qualifier, still no basis
**Mechanism status:** shipped (partially, on windows only)

## Template for new entries

```markdown
## IC-N — <the class>
**Mechanism status:** none yet | designed | shipped (<what>)
```
";

/// The hook script's mechanism-basis scan and predicate agree with these, on a fixture the corpus
/// cannot reach.
///
/// Required by the porting contract in
/// `docs/issues/archive/2026-09-11-three-ledger-rules-are-tested-but-not-enforced-at-commit-time.md`.
///
/// **Two arms, because the halves fail in different directions.** A broken SCAN over-collects
/// (the fenced specimen) or under-collects, and a broken PREDICATE mis-classifies what it is
/// handed. A single "same verdict on the live ledger" comparison would be two empty lists — the
/// ledger has no bare verdict today, by design, which is the state this rule exists to preserve.
///
/// Mutation that must kill this: in the Python, drop the fence toggle, measure the whole field
/// instead of the remainder, decide on the verdict word instead of using it to locate a prefix,
/// or treat a `(qualifier)` as a basis.
#[test]
fn the_hook_script_agrees_on_the_mechanism_basis_scan() {
    let mut child = Command::new("python3")
        .args([
            "scripts/pre-commit-ledger-counts.py",
            "--fixture-mechanism-basis",
        ])
        .current_dir(repo_root())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("python3 failed to spawn");
    child
        .stdin
        .take()
        .expect("stdin piped")
        .write_all(MECHANISM_BASIS_FIXTURE.as_bytes())
        .expect("write fixture");
    let out = child.wait_with_output().expect("hook script failed");
    assert!(out.status.success(), "script exited non-zero");

    #[derive(serde::Deserialize)]
    struct Reply {
        statuses: Vec<(String, String)>,
        unbasised: Vec<String>,
    }
    let theirs: Reply =
        serde_json::from_slice(&out.stdout).expect("script must emit a JSON object");

    assert_eq!(
        mechanism_statuses(MECHANISM_BASIS_FIXTURE),
        theirs.statuses,
        "this gate and scripts/pre-commit-ledger-counts.py disagree about which \
         `**Mechanism status:**` fields exist, or what their bodies are"
    );

    let mine: Vec<String> = mechanism_statuses(MECHANISM_BASIS_FIXTURE)
        .into_iter()
        .filter(|(_, body)| is_unbasised(body))
        .map(|(ic, _)| ic)
        .collect();
    assert_eq!(
        mine, theirs.unbasised,
        "this gate and scripts/pre-commit-ledger-counts.py disagree about which are bare verdicts"
    );

    // Known answers, which is what separates "both agree" from "both correct". Two
    // implementations broken the same way agree perfectly.
    assert_eq!(
        theirs.unbasised,
        vec!["IC-1", "IC-4", "IC-6", "IC-7", "IC-8", "IC-10"],
        "IC-1 bare; IC-4 a parenthetical qualifier and nothing else; IC-6/7/8 verdict wordings \
         absent from the list, which must still be caught by measuring the whole field; IC-10 the \
         only row that exercises the parenthetical arm DISCRIMINATINGLY — its qualifier is 28 \
         characters, so dropping the strip makes it read as a basis, where IC-4's short one is \
         flagged either way"
    );

    // The fence arm. `## IC-N` inside the template block is a worked example, and collecting it
    // would make the check permanently red on a ledger that is correct.
    assert_eq!(
        theirs.statuses.len(),
        10,
        "the fenced template specimen must not be collected: {:?}",
        theirs.statuses.iter().map(|(i, _)| i).collect::<Vec<_>>()
    );
    assert!(
        !theirs.statuses.iter().any(|(i, _)| i == "IC-"),
        "an `IC-` with no digits is the template's `## IC-N` leaking past the fence: {:?}",
        theirs.statuses
    );
}

// ---------------------------------------------------------------------------
// `Mechanism status:` falsifier rows
// ---------------------------------------------------------------------------

/// One declared falsifier: ``falsifier: <glob> expect=absent|present`` in a code span.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Falsifier {
    ic: String,
    glob: String,
    expect: String,
}

/// What [`mechanism_falsifier_scan`] found in a ledger: the declarations that parse, and every
/// span or line that LOOKED like one and did not. `(entry id, offending text, reason)`.
#[derive(Debug, Default, PartialEq, Eq)]
struct FalsifierScan {
    falsifiers: Vec<Falsifier>,
    malformed: Vec<(String, String, String)>,
}

/// The `**Label:**` at the start of `line`, if it is a class-entry field label (`Valid`,
/// `Members`, `Promotes to`, ...): letters and spaces, at most 24, closed by `:**`. A bold
/// sentence that merely begins a paragraph is not a label, so it does not end a field.
fn field_label(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("**")?;
    let end = rest.find(":**")?;
    let label = &rest[..end];
    if end == 0 || end > 24 || !label.chars().all(|c| c.is_ascii_alphabetic() || c == ' ') {
        return None;
    }
    Some(label)
}

/// Single-backtick spans of `line`, and the line with them removed. An unclosed final backtick
/// opens nothing: its tail stays in the remainder.
fn backtick_spans(line: &str) -> (Vec<String>, String) {
    let parts: Vec<&str> = line.split('`').collect();
    let mut spans = Vec::new();
    let mut rest = String::new();
    for (i, part) in parts.iter().enumerate() {
        if i % 2 == 1 && i < parts.len() - 1 {
            spans.push((*part).to_owned());
        } else {
            rest.push_str(part);
        }
    }
    (spans, rest)
}

/// Why `glob` cannot be a falsifier glob, if it cannot. Everything refused here would otherwise
/// be silently read as a literal (`[ab]`), silently widened, or silently match nothing (`..`,
/// a leading `/`), so the answer is a refusal and not a guess.
fn glob_error(glob: &str) -> Option<String> {
    if glob.is_empty() {
        return Some("the glob is empty".to_owned());
    }
    if glob.starts_with('/') {
        return Some("the glob is absolute; paths are repo-relative".to_owned());
    }
    if let Some(c) = glob.chars().find(|c| "[]{}\\".contains(*c)) {
        return Some(format!(
            "`{c}` is not glob syntax here (only `*`, `?` and a whole `**` segment are) and \
             would be read as a literal; a path containing it cannot be declared"
        ));
    }
    for seg in glob.split('/') {
        if seg.is_empty() {
            return Some("the glob has an empty segment (`//` or a trailing `/`)".to_owned());
        }
        if seg == "." || seg == ".." {
            return Some(format!(
                "`{seg}` segment; paths are repo-relative and normalised"
            ));
        }
        if seg.contains("**") && seg != "**" {
            return Some("`**` is only a whole segment".to_owned());
        }
    }
    None
}

fn seg_match(pat: &[char], text: &[char]) -> bool {
    match pat.split_first() {
        None => text.is_empty(),
        Some((&'*', rest)) => (0..=text.len()).any(|k| seg_match(rest, &text[k..])),
        Some((&'?', rest)) => !text.is_empty() && seg_match(rest, &text[1..]),
        Some((c, rest)) => text.first() == Some(c) && seg_match(rest, &text[1..]),
    }
}

fn match_segs(pat: &[&str], path: &[&str]) -> bool {
    match pat.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|k| match_segs(rest, &path[k..])),
        Some((seg, rest)) => {
            let p: Vec<char> = seg.chars().collect();
            !path.is_empty()
                && seg_match(&p, &path[0].chars().collect::<Vec<char>>())
                && match_segs(rest, &path[1..])
        }
    }
}

/// Does `path` (repo-relative, `/`-separated) match `pattern`? `*` and `?` stay inside one
/// segment, a whole `**` segment matches zero or more segments, nothing else is special, and a
/// leading `.` is not special either.
fn glob_match(pattern: &str, path: &str) -> bool {
    let p: Vec<&str> = pattern.split('/').collect();
    let s: Vec<&str> = path.split('/').collect();
    match_segs(&p, &s)
}

/// The directory a glob is anchored under: the segments before the first wildcard segment,
/// never counting the last segment (the file part). `scripts/*index*` -> `scripts/`.
fn glob_dir_prefix(glob: &str) -> String {
    let segs: Vec<&str> = glob.split('/').collect();
    let first_wild = segs
        .iter()
        .position(|s| s.contains('*') || s.contains('?'))
        .unwrap_or(segs.len());
    let n = first_wild.min(segs.len() - 1);
    if n == 0 {
        String::new()
    } else {
        format!("{}/", segs[..n].join("/"))
    }
}

fn mechanism_falsifier_scan(text: &str) -> FalsifierScan {
    let mut scan = FalsifierScan::default();
    let mut id: Option<String> = None;
    let mut in_field = false;
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        if let Some(rest) = line.strip_prefix("## IC-") {
            id = rest
                .split_whitespace()
                .next()
                .map(|n| format!("IC-{}", n.trim_end_matches(|c: char| !c.is_ascii_digit())));
            in_field = false;
            continue;
        }
        if line.starts_with('#') {
            in_field = false;
            continue;
        }
        let body = if let Some(b) = line.strip_prefix("**Mechanism status:**") {
            in_field = id.is_some();
            b
        } else if field_label(line).is_some() {
            in_field = false;
            continue;
        } else if in_field {
            line
        } else {
            continue;
        };
        let Some(ic) = id.clone() else { continue };
        let (spans, rest) = backtick_spans(body);
        for span in spans {
            let t = span.trim_start().to_ascii_lowercase();
            let Some(after) = t.strip_prefix("falsifier") else {
                continue;
            };
            if !after.trim_start().starts_with(':') {
                continue; // the word in a span is a mention, not a declaration
            }
            let parts: Vec<&str> = span.split(' ').collect();
            if parts.len() != 3
                || parts[0] != "falsifier:"
                || !(parts[2] == "expect=absent" || parts[2] == "expect=present")
            {
                scan.malformed.push((
                    ic.clone(),
                    span.clone(),
                    "expected exactly `falsifier: <glob> expect=absent|present`, single spaces, \
                     lower case"
                        .to_owned(),
                ));
                continue;
            }
            if let Some(why) = glob_error(parts[1]) {
                scan.malformed.push((ic.clone(), span.clone(), why));
                continue;
            }
            scan.falsifiers.push(Falsifier {
                ic: ic.clone(),
                glob: parts[1].to_owned(),
                expect: parts[2]["expect=".len()..].to_owned(),
            });
        }
        if rest.contains("expect=absent") || rest.contains("expect=present") {
            scan.malformed.push((
                ic,
                line.trim().to_owned(),
                "`expect=` outside a `falsifier:` code span declares nothing and would be \
                 silently ignored"
                    .to_owned(),
            ));
        }
    }
    scan
}

/// Everything wrong with the ledger's falsifiers against `paths`, one line each, in a fixed
/// order: malformed spans first (scan order), then declarations (scan order). The first word of
/// each line is the entry id.
///
/// Three kinds of finding, and a falsifier that cannot be read is NEVER skipped:
/// - malformed — see [`mechanism_falsifier_scan`] and [`glob_error`];
/// - dead — the glob is anchored under a directory no tracked file lives in, so `expect=absent`
///   would hold for any reason at all (an absence assertion over an empty population);
/// - violated — the tree contradicts the declared expectation.
fn falsifier_problems(text: &str, paths: &[String]) -> Vec<String> {
    let scan = mechanism_falsifier_scan(text);
    let mut out: Vec<String> = scan
        .malformed
        .iter()
        .map(|(ic, span, why)| format!("{ic} -- malformed `{span}`: {why}"))
        .collect();
    for f in &scan.falsifiers {
        let prefix = glob_dir_prefix(&f.glob);
        if !prefix.is_empty() && !paths.iter().any(|p| p.starts_with(&prefix)) {
            out.push(format!(
                "{} -- dead `falsifier: {} expect={}`: no tracked file lives under `{prefix}`, \
                 so the glob would hold expect=absent whatever the tree contains",
                f.ic, f.glob, f.expect
            ));
            continue;
        }
        let matched: Vec<&String> = paths.iter().filter(|p| glob_match(&f.glob, p)).collect();
        let holds = (f.expect == "present") == !matched.is_empty();
        if !holds {
            let found = if matched.is_empty() {
                "nothing matches".to_owned()
            } else {
                let shown: Vec<&str> = matched.iter().take(3).map(|s| s.as_str()).collect();
                let more = matched.len().saturating_sub(3);
                if more > 0 {
                    format!("matched {} (+{more} more)", shown.join(", "))
                } else {
                    format!("matched {}", shown.join(", "))
                }
            };
            out.push(format!(
                "{} -- violated `falsifier: {} expect={}`: {found}",
                f.ic, f.glob, f.expect
            ));
        }
    }
    out
}

/// Every path the git index tracks, deduplicated and sorted: the tree a falsifier is evaluated
/// against. The index and not the working tree, for the same reason [`ledger_text_at`] reads
/// the index: the hook asks the question of the commit being made.
fn tracked_paths(repo: &std::path::Path) -> Vec<String> {
    let out = Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(repo)
        .output()
        .expect("git ls-files failed to run — this gate needs a git checkout");
    assert!(
        out.status.success(),
        "git ls-files exited {:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    let set: BTreeSet<String> = String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect();
    set.into_iter().collect()
}

/// The shared fixture: every arm of the grammar, with known answers.
const FALSIFIER_FIXTURE: &str = "\
## IC-1 — three declarations that hold
**Mechanism status:** partial, `falsifier: scripts/a.sh expect=present` and `falsifier: scripts/*.zzz expect=absent`.
- a second row, `falsifier: docs/**/*.md expect=present`
**Valid:** invariant

## IC-2 — one violated, one dead, seven malformed
**Mechanism status:** none yet.
- `falsifier: scripts/a.sh expect=absent`
- `falsifier:  scripts/a.sh expect=absent`
- `Falsifier: scripts/a.sh expect=absent`
- `falsifier: scripts/a.sh expect=maybe`
- `falsifier: scripts/[ab].sh expect=present`
- `falsifier: nodir/*.sh expect=absent`
- `falsifier: ../x expect=absent`
- expect=absent written as bare prose
- `falsifier:`
**Valid:** invariant

## IC-3 — a mention is not a declaration, and a fence is the escape
**Mechanism status:** the word `falsifier` in a span is a mention.

```text
`falsifier: nodir/x expect=absent`
```
**Valid:** invariant

`falsifier: nodir/x expect=absent` after the next field is outside the field.

## IC-4 — a heading ends the field
**Mechanism status:** x
## a prose heading
`falsifier: nodir/x expect=absent`
";

fn fixture_paths() -> Vec<String> {
    ["scripts/a.sh", "scripts/b.sh", "docs/x/y.md", "docs/z.md"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect()
}

/// The scan, the glob and the evaluation each return both answers on a fixture the corpus
/// cannot hold: the live ledger has one migrated field and it is correct, so its answer is the
/// empty list and a corpus-driven check is green whether the scan works or is deleted.
#[test]
fn the_mechanism_falsifier_scan_discriminates() {
    // Glob semantics, once: `*` and `?` stay inside a segment, `**` is a whole segment.
    for (pat, path, want) in [
        ("scripts/*.sh", "scripts/a.sh", true),
        ("scripts/*.sh", "scripts/x/a.sh", false),
        ("scripts/**", "scripts/x/a.sh", true),
        ("**/a.sh", "a.sh", true),
        ("docs/**/*.md", "docs/z.md", true),
        ("a?c", "abc", true),
        ("a?c", "a/c", false),
        ("*", ".hidden", true),
        ("scripts/a.sh", "scripts/a.shx", false),
    ] {
        assert_eq!(glob_match(pat, path), want, "glob_match({pat:?}, {path:?})");
    }

    let scan = mechanism_falsifier_scan(FALSIFIER_FIXTURE);
    let ics = |ic: &str| scan.falsifiers.iter().filter(|f| f.ic == ic).count();
    assert_eq!(ics("IC-1"), 3, "{:?}", scan.falsifiers);
    assert_eq!(ics("IC-2"), 2, "{:?}", scan.falsifiers);
    assert_eq!(
        ics("IC-3") + ics("IC-4"),
        0,
        "a fenced span, a plain mention, text after the next field and text after a heading \
         are not declarations: {:?}",
        scan.falsifiers
    );
    assert_eq!(
        scan.malformed.len(),
        7,
        "double space, capital F, bad expect, `[` in the glob, `..`, bare `expect=`, empty \
         body: {:?}",
        scan.malformed
    );
    assert!(scan.malformed.iter().all(|(ic, _, _)| ic == "IC-2"));

    let problems = falsifier_problems(FALSIFIER_FIXTURE, &fixture_paths());
    assert_eq!(
        problems.len(),
        9,
        "7 malformed + 1 violated + 1 dead: {problems:#?}"
    );
    assert!(
        problems
            .iter()
            .any(|p| p.contains("violated") && p.contains("scripts/a.sh")),
        "{problems:#?}"
    );
    assert!(
        problems.iter().any(|p| p.contains("nodir/")),
        "a glob under a directory with no tracked file holds expect=absent whatever the tree \
         contains, so it must be refused: {problems:#?}"
    );
    assert!(
        problems.iter().all(|p| p.starts_with("IC-2")),
        "IC-1 holds and IC-3/IC-4 declare nothing: {problems:#?}"
    );
}

/// The instance this whole mechanism exists for, replayed on fixture trees.
///
/// `0dea2246` wrote "Nothing owns ... the git index" into `IC-17`; `99d5acac`, 64 minutes later,
/// added four files under `scripts/` that own it, and touched nothing in the ledger. The two
/// trees below are that history's `scripts/` listing cut down to the names that matter; they
/// are literals and not a checkout, so the test cannot be broken by a rebase.
///
/// `is_unbasised` could not flip here — the original field had a basis (a commit and two
/// names) — which is why the field survived the basis gate for a day.
#[test]
fn a_falsifier_would_have_flipped_on_the_original_stale_field() {
    let field = "\
## IC-17 — a shared resource carries no owner
**Mechanism status:** partial — an outbound `unreviewed-content` gate for the commit path. Nothing owns the working tree, the git index, or `entry_high_water_<PREFIX>`. `falsifier: scripts/*index* expect=absent`
**Valid:** dated 2026-09-01
";
    let before: Vec<String> = [
        ".pre-commit-config.yaml",
        "scripts/build-windows.sh",
        "scripts/install-lsp.sh",
        "scripts/peer-sessions.sh",
        "scripts/pre-commit-unreviewed-content.sh",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    let mut after = before.clone();
    after.extend(
        [
            "scripts/install-hooks.sh",
            "scripts/post-index-change-stage-log.sh",
            "scripts/pre-commit-foreign-index.sh",
            "scripts/prepare-commit-msg-session-id.sh",
        ]
        .iter()
        .map(|s| (*s).to_owned()),
    );

    let body = &mechanism_statuses(field)[0].1;
    assert!(
        !is_unbasised(body),
        "the original field carried a basis, so the basis gate was blind to it by construction"
    );
    assert!(
        falsifier_problems(field, &before).is_empty(),
        "at 0dea2246 the claim was true and the falsifier must hold"
    );
    let flipped = falsifier_problems(field, &after);
    assert_eq!(flipped.len(), 1, "{flipped:#?}");
    assert!(
        flipped[0].contains("violated")
            && flipped[0].contains("scripts/post-index-change-stage-log.sh"),
        "at 99d5acac the falsifier must flip and name what falsified it: {flipped:#?}"
    );
}

/// No declared falsifier in the ledger is violated, malformed, or aimed at a directory the tree
/// does not have.
///
/// **What this is not.** It does not prove a `**Mechanism status:**` true. A falsifier is a
/// tripwire on a NAME the author guessed, and it can only flip when the mechanism that lands
/// matches that name. A resource nobody declared a falsifier for stays invisible — which is how
/// the original field went stale — and so does a mechanism built under a name the glob did not
/// anticipate. Scope is deliberate: new or edited fields, with `IC-17` the first migrated one.
/// `docs/issues/archive/2026-09-02-a-worklist-field-announcing-an-absence-outlives-the-mechanism.md`
#[test]
fn no_mechanism_status_falsifier_is_violated() {
    let paths = tracked_paths(&repo_root());
    assert!(
        paths.len() > 500,
        "expected the whole tracked tree; got {} paths — an expect=absent falsifier is \
         satisfied by an empty tree",
        paths.len()
    );
    let text = ledger_text();
    let scan = mechanism_falsifier_scan(&text);
    assert!(
        scan.falsifiers.iter().any(|f| f.ic == "IC-17"),
        "IC-17 is the first migrated field and declares no falsifier: the scan found {:?}, so \
         this gate is checking nothing",
        scan.falsifiers
    );
    let problems = falsifier_problems(&text, &paths);
    assert!(
        problems.is_empty(),
        "a `**Mechanism status:**` falsifier fails:\n  {}\n\n\
         VIOLATED: the claim the field makes about the tree stopped being true. Re-read the \
         field against the code and correct the sentence, then the falsifier.\n\
         MALFORMED / DEAD: grammar and semantics are in docs/trackers/issue-clusters.md \
         § *Falsifier rows*. A falsifier that cannot be read is never skipped.",
        problems.join("\n  ")
    );
}

/// The hook's falsifier scan and evaluation agree with these, on [`FALSIFIER_FIXTURE`].
///
/// Compares the full `problems` strings and not only their count: two implementations broken
/// the same way agree on a count. Mutation that must kill this: in the Python, let `*` cross
/// `/`, drop the dead-prefix check, or skip the bare-`expect=` line.
#[test]
fn the_hook_script_agrees_on_the_mechanism_falsifier_scan() {
    let mut child = Command::new("python3")
        .args([
            "scripts/pre-commit-ledger-counts.py",
            "--fixture-mechanism-falsifier",
        ])
        .current_dir(repo_root())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("python3 failed to spawn");
    let input = serde_json::json!({ "text": FALSIFIER_FIXTURE, "paths": fixture_paths() });
    child
        .stdin
        .take()
        .expect("stdin piped")
        .write_all(input.to_string().as_bytes())
        .expect("write fixture");
    let out = child.wait_with_output().expect("hook script failed");
    assert!(out.status.success(), "script exited non-zero");

    #[derive(serde::Deserialize)]
    struct Reply {
        falsifiers: Vec<(String, String, String)>,
        malformed: Vec<(String, String, String)>,
        problems: Vec<String>,
    }
    let theirs: Reply =
        serde_json::from_slice(&out.stdout).expect("script must emit a JSON object");

    let scan = mechanism_falsifier_scan(FALSIFIER_FIXTURE);
    let mine: Vec<(String, String, String)> = scan
        .falsifiers
        .iter()
        .map(|f| (f.ic.clone(), f.glob.clone(), f.expect.clone()))
        .collect();
    assert_eq!(
        mine, theirs.falsifiers,
        "declarations differ between the gate and the hook"
    );
    assert_eq!(
        scan.malformed, theirs.malformed,
        "malformed spans differ between the gate and the hook"
    );
    assert_eq!(
        falsifier_problems(FALSIFIER_FIXTURE, &fixture_paths()),
        theirs.problems,
        "this gate and scripts/pre-commit-ledger-counts.py disagree about what is wrong"
    );
    assert_eq!(
        theirs.problems.len(),
        9,
        "known answer: {:#?}",
        theirs.problems
    );
}

/// No class field states a live bare `n=` — the ledger stores no derived count.
///
/// Renamed from `every_bare_n_in_a_class_field_matches_the_corpus` on 2026-09-02, when the
/// assertion inverted. Records elsewhere citing the old name are narrating events that happened
/// under it and are correct as written; this note is the disambiguator that lets the old name
/// still be grepped to its successor.
///
/// **This is the inversion of a gate, not its deletion.** It used to assert that every bare
/// `n=` *equalled* the corpus. The counts are exactly derivable
/// (`scripts/probe-cluster-census.py`), and storing a derived value in a file 22 classes share
/// made every bug filer edit it: three surfaces carried the number, and a peer's commit staled
/// yours between deriving it and committing it. Measured 2026-09-01 — three separate
/// re-derivations invalidated inside one session, so no amount of care held them.
///
/// A backticked `` `n=N` `` is untouched and still means what it always meant: a QUOTATION of a
/// superseded figure, preserved with its derivation. The migration wrapped every live claim in
/// backticks rather than deleting it, so no sentence lost its history — only its obligation to
/// stay current.
///
/// **Why this absence assertion is not vacuous.** It is monotone under parser failure by
/// construction: a `bare_n_values` that matches nothing yields an empty list and passes green
/// forever. What stands against that is [`the_bare_n_claim_parser_discriminates`], which runs
/// over a fixture with known answers and proves the parser still finds a bare `n=` that IS
/// there. The pairing is the coverage; neither half is worth anything alone, and the fixture
/// half must never be weakened to the live ledger — a corpus with no bare `n=` in it cannot
/// discriminate a working parser from a broken one.
///
/// **What replaced the forcing function this gate used to be.** The count is what made a ledger
/// edit *mandatory*: an author wrote the per-member derivation while satisfying the refusal.
/// Measured on `1b92a7de` — one bug filing added **1,508 characters** of hand-authored,
/// non-derivable prose across the three lines it had to touch for the number. Removing the
/// number alone would have removed the reason anyone writes that, and nothing would report the
/// thinning: a `**Members:**` with 22 members and no derivations reads identically to one with
/// full derivations, to every query. `scripts/pre-commit-ledger-counts.py` now asks for the
/// prose instead — a commit that adds a member to a class must change that class's
/// `**Members:**` line. Found by `codescout-17` (sessionId `9716a130`), which measured its own
/// commit rather than accepting the premise it was handed.
///
/// Mutation that must kill this: reintroduce a bare `n=` into any `**Members:**` or
/// `**Promotes to:**` field.
#[test]
fn no_class_field_states_a_bare_n() {
    let valid = valid_slugs();

    let stored: Vec<String> = bare_n_claims(&valid)
        .into_iter()
        .map(|(slug, field, n)| format!("cluster/{slug} — **{field}:** stores a bare n={n}"))
        .collect();

    assert!(
        stored.is_empty(),
        "these class fields store a derived count:\n  {}\n\n\
         The ledger no longer stores counts — derive them with \
         `python3 scripts/probe-cluster-census.py`. A stored count in a file 22 classes share \
         made every bug filer edit it, and a peer's commit staled yours between deriving it and \
         committing it.\n\n\
         If you meant to QUOTE a figure — which the house style encourages, with its derivation \
         — wrap it in backticks. A backticked count is a quotation and is deliberately not \
         checked. If you meant to state today's count, don't: cite the probe instead, so the \
         sentence cannot decay.",
        stored.join("\n  ")
    );
}

/// The bare-`n=` parser reads the right numbers and keys them to the right class.
///
/// Pure-fixture, because a parser that only ever runs against the live ledger cannot be shown to
/// read the right thing — it can only be shown not to have complained. Four discriminations,
/// each a real shape in the corpus:
///
/// 1. **Backticked is skipped, by SPAN not adjacency.** `IC-6` legitimately writes *"took it
///    from `n=2` to `n=27`"* with tight tokens; the fixture also carries a backticked PHRASE
///    wrapping two `n=`s, because the natural way to quote a superseded LINE is to wrap the
///    line. An adjacency check passes every other assertion in this test and lets those two
///    through — that version shipped, at `cd17a58c`.
/// 2. **Both fields are read.** `**Promotes to:**` is where the four measured drifts lived.
/// 3. **A slug spans its own section and no further.** `IC-2` declares one and states no count;
///    `IC-3` states a count and declares no slug. Only the `## IC-` reset stops `IC-3`'s 99
///    being filed under `beta` — a silent wrong answer, the worst shape available here.
/// 4. **A bare `n=` on a non-field line is not a claim.** `**Claim:**` prose is not gated.
/// 5. **A DANGLING backtick opens nothing — the tail stays CHECKED.** `IC-4`'s 42 follows a
///    lone backtick and must come back as a claim. This is the property the span rewrite could
///    have broken in the SILENT direction, which adjacency structurally could not: an unbalanced
///    span swallowing the rest of the line would skip real claims with nothing to show for it.
///    It was a comment on `bare_n_values` until `codescout-3e` measured it from outside; a
///    property worth an external measurement is worth a test.
///
/// **The ORDER of `IC-2` and `IC-3` is what makes discrimination 3 able to fail.** A slug now
/// spans two fields, so it is no longer consumed on use and the `## IC-` reset is the only
/// clearing mechanism — which makes the leak reachable from more shapes than before, not fewer.
/// Separate these two sections and the mutation survives: measured, on the previous version of
/// this fixture, which put them apart.
///
/// Mutations that must kill this: drop the backtick check in `bare_n_values`; drop the
/// `"**Promotes to:**"` entry from `FIELDS`; replace the `## IC-` arm with `false`.
#[test]
fn the_bare_n_claim_parser_discriminates() {
    let valid: BTreeSet<String> = ["alpha", "beta", "gamma"]
        .iter()
        .map(|s| s.to_string())
        .collect();

    let ledger = "\
## IC-1 — first
**Slug:** `cluster/alpha`
**Members:** `filter={...}` — n=7, 2026-09-01. The backfill took it from `n=2` to `n=27`.
**Promotes to:** `not yet` — n=7, below the bar. This field read `n=4` until today.\n\
**Promotes to:** `not yet` — n=7 again. `The backfill took it from n=98 to n=99` overnight.
**Claim:** a sentence mentioning n=1234 that is not a judgement field.

## IC-2 — declares a slug but states no count
**Slug:** `cluster/beta`
**Claim:** something.

## IC-3 — states a count but declares no slug
**Members:** `filter={...}` — n=99, by query.

## IC-4 — fourth
**Slug:** `cluster/gamma`
**Members:** `filter={...}` — n=2, by query.
**Promotes to:** A stray ` backtick opens here, and a stale n=42 follows it.
";
    let got = parse_bare_n_claims(ledger, &valid);

    assert_eq!(
        got,
        vec![
            ("alpha".to_string(), "Members".to_string(), 7),
            ("alpha".to_string(), "Promotes to".to_string(), 7),
            ("alpha".to_string(), "Promotes to".to_string(), 7),
            ("gamma".to_string(), "Members".to_string(), 2),
            ("gamma".to_string(), "Promotes to".to_string(), 42),
        ],
        "expected exactly alpha's two bare claims and gamma's one.\n\
         - `n=2`/`n=27`/`n=4` are BACKTICKED TOKENS and must be skipped\n\
         - n=98/n=99 sit inside a backticked PHRASE and must ALSO be skipped: the escape is \
           span-based, not adjacency-based. An adjacency check passes every other assertion \
           here and lets these two through as live claims — that shipped, and was found by \
           testing rather than by review\n\
         - n=1234 sits on a `**Claim:**` line, which is not a gated field\n\
         - n=99 belongs to a section that declares no slug; it must be DROPPED, never filed \
           under `beta` — that is IC-3's count leaking across a section boundary into the last \
           slug that happened to be set\n\
         - `beta` states no count and must appear nowhere, so the vacuity guard reports it"
    );
}

/// The pre-commit hook script derives the same counts this gate does.
///
/// `scripts/pre-commit-ledger-counts.py` duplicates the parse logic above on purpose: a cargo
/// invocation in the commit path costs ~7s warm and blocks unboundedly on the shared
/// `target/` lock, which on a ten-session checkout is a worse failure than the one it guards.
/// The duplication is the price; **this test is what stops it becoming drift.** Change either
/// derivation and this reddens until you change the other — a mechanism, not a resolution to
/// keep them in sync.
///
/// **Why `--source=index` now, and not `--source=worktree`.** This test used to point both
/// sides at the working tree, on the reasoning that comparing them against *different*
/// substrates would fail on any dirty tree — true, but it stopped being the right substrate
/// once the Rust side moved to the index (see
/// `docs/issues/archive/2026-09-01-cluster-count-gate-lists-the-index-but-reads-the-worktree.md`):
/// `declared_counts`, `actual_counts` and `bare_n_claims` all read `ledger_text()`, which is
/// index-scoped now. Pointing this comparison at `--source=worktree` would compare the
/// worktree against the index and fail on any staged-but-uncommitted edit to the ledger or a
/// bug file — reintroducing the exact transient-disagreement class the bug named, one layer
/// up. `--source=index` keeps both sides of *this* test on the same world the Rust functions
/// now use, which is what the substrate-matching requirement below actually asks for — it was
/// never tied to a specific substrate, only to the two sides agreeing.
///
/// **What this test is evidence for — measured 2026-10-01 by mutation, not read off the code.**
/// Only the `actual` comparison carries signal. On the live corpus `declared` and `claimed` come
/// back EMPTY from both sides, because they are what `no_index_row_stores_a_count` and
/// `no_class_field_states_a_bare_n` hold at zero, so those two assertions are equalities over
/// nothing: mutating either parser's count cell, or either `parse_bare_n_claims` field, in either
/// language, SURVIVES this test (6 of 6). Those parsers are held by
/// `the_ledger_parsers_agree_on_a_fixture` (both languages, known answers pinned) and, for the
/// Rust twins, by `the_index_count_parser_discriminates` and
/// `the_bare_n_claim_parser_discriminates`. What does kill THIS test is a change to the `actual`
/// derivation: dropping the inline-`[a, b]` arm from the Python `cluster_tags` did, though corpus
/// coverage of that arm is incidental and `the_hook_script_agrees_on_both_yaml_tag_styles` is what
/// holds it unconditionally. An earlier version of this comment named a `parse_index_counts`
/// mutation as one that must kill this test; it does not, and a reader who trusted it would credit
/// this test with coverage of a parser it never exercises.
#[test]
fn the_hook_script_agrees_on_the_cluster_parsers() {
    let out = Command::new("python3")
        .args([
            "scripts/pre-commit-ledger-counts.py",
            "--source=index",
            "--json",
        ])
        .current_dir(repo_root())
        .output()
        .expect("python3 failed to run — the hook script needs it, so this gate does too");
    assert!(
        out.status.success(),
        "hook script exited {:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );

    let got: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("hook script must emit JSON under --json");

    let valid = valid_slugs();

    // INERT on the live corpus: `claimed` is empty on both sides (the ledger states no bare `n=`;
    // `no_class_field_states_a_bare_n` requires exactly that), so this is nothing equals nothing.
    // It reds only if ONE side starts producing output. The parsers themselves are held by
    // `the_ledger_parsers_agree_on_a_fixture`, not by this assertion.
    let theirs_claimed: Vec<(String, String, usize)> =
        serde_json::from_value(got["claimed"].clone()).expect("list of [slug, field, n]");
    assert_eq!(
        bare_n_claims(&valid),
        theirs_claimed,
        "`claimed` disagrees between this gate and scripts/pre-commit-ledger-counts.py"
    );

    // `declared` is INERT here for the same reason as `claimed` above: the Index table stores no
    // count (`no_index_row_stores_a_count`), so both sides return `{}`. `actual` is the arm that
    // carries this test; `declared` is held by `the_ledger_parsers_agree_on_a_fixture`.
    for (field, mine) in [
        ("declared", declared_counts(&valid)),
        ("actual", actual_counts(&valid)),
    ] {
        let theirs: BTreeMap<String, usize> =
            serde_json::from_value(got[field].clone()).expect("map of slug -> count");
        assert_eq!(
            mine, theirs,
            "`{field}` disagrees between this gate and scripts/pre-commit-ledger-counts.py.\n\
             The two derivations have drifted — fix whichever is wrong, in BOTH languages.\n\
             Reproduce: python3 scripts/pre-commit-ledger-counts.py --source=index --json"
        );
    }
}

/// The hook script must never let `subprocess` decode git's output, on any `--source`.
///
/// `text=True` decodes with the LOCALE's encoding: cp1252 on the Windows runners, where
/// CPython decodes a pipe inside `Popen._readerthread` and swallows the error, so `stdout`
/// comes back `None` with `returncode == 0`. `read()` took that for "file absent", so the
/// two class files holding a byte cp1252 leaves undefined (`0x9d`, in IC-14 and IC-5)
/// vanished from the ledger on Windows only. The parity test above then reddened there
/// with those two clusters missing from the script's side (`8efcf7dba0d8a327`).
///
/// The parity test cannot catch the cause on Linux: this host's locale is UTF-8, so both
/// sides agree. This one asserts the INVARIANT instead, which holds or fails on every
/// platform. The guard refuses any text-mode `Popen` the script constructs. It does not
/// depend on the corpus containing a bad byte, which a tidy-up could remove.
#[test]
fn the_hook_script_decodes_git_output_itself_never_through_the_locale() {
    // Refuse every text-mode Popen. `run`, `check_output` and friends all construct one,
    // and `subprocess.run` looks `Popen` up in its own module at call time.
    const GUARD: &str = r#"
import runpy, subprocess, sys
_Popen = subprocess.Popen
class _NoTextMode(_Popen):
    def __init__(self, *a, **k):
        if any(k.get(f) for f in ("text", "universal_newlines", "encoding", "errors")):
            raise SystemExit("TEXT-MODE SUBPROCESS: %r" % (a[0] if a else k.get("args"),))
        super().__init__(*a, **k)
subprocess.Popen = _NoTextMode
script = sys.argv[1]
sys.argv = [script, *sys.argv[2:]]
runpy.run_path(script, run_name="__main__")
"#;
    for source in ["--source=index", "--source=head", "--source=worktree"] {
        let out = Command::new("python3")
            .args([
                "-c",
                GUARD,
                "scripts/pre-commit-ledger-counts.py",
                source,
                "--json",
            ])
            .current_dir(repo_root())
            .output()
            .expect("python3 failed to run");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success() && !stderr.contains("TEXT-MODE SUBPROCESS"),
            "{source}: the hook script let subprocess decode git's output with the locale \
             encoding (exit {:?}): {stderr}",
            out.status.code()
        );
    }
}

/// The Index table stores no count — every row is title, slug, verdict, mechanism, and nothing
/// derived.
///
/// Renamed from `every_index_count_matches_the_corpus` on 2026-09-02, when the assertion
/// inverted. Records elsewhere citing the old name narrate events that happened under it and are
/// correct as written; this note is the disambiguator that lets the old name be grepped to its
/// successor.
///
/// The `n` column was a stored copy of a value derived twice already —
/// [`actual_counts`] here and `actual_counts` in `scripts/pre-commit-ledger-counts.py`. Storing
/// it made every bug filer edit a file 22 classes share, and it went stale by **concurrency**
/// rather than neglect: measured 2026-09-01, three separate hand re-derivations were invalidated
/// inside one session by peers filing bugs into the same checkout, so the sweep's own result was
/// falsified by the next commit and no amount of care held it.
///
/// **What did NOT move out of the row, and why the distinction is the whole design.** Subsystem
/// spread, the promotion verdict and mechanism status are *adjudications* — no query derives
/// them, so they stay. The row used to mix a derived counter with a human verdict, which is
/// exactly why bumping the counter forced a write to the verdict's file.
///
/// **Vacuity.** This is an absence assertion and is monotone under parser failure — a
/// [`parse_index_counts`] that matched nothing would pass it green forever. What stands against
/// that is [`the_index_count_parser_discriminates`], which feeds a fixture with known answers and
/// proves the parser still finds a count that IS there. Its sibling
/// [`every_declared_class_has_an_index_row`] separately proves the rows are still being parsed
/// at all, over a count-free parser, so a table that stopped matching cannot hide here.
///
/// Live counts: `python3 scripts/probe-cluster-census.py`.
///
/// Mutation that must kill this: re-add an `n` cell to any Index row.
#[test]
fn no_index_row_stores_a_count() {
    let valid = valid_slugs();
    let stored = declared_counts(&valid);

    let rows: Vec<String> = stored
        .iter()
        .map(|(slug, n)| format!("cluster/{slug} — Index row stores {n}"))
        .collect();

    assert!(
        rows.is_empty(),
        "the Index table stores derived counts:\n  {}\n\n\
         The `n` column was removed on 2026-09-02. It was a stored copy of a value derived twice \
         already, and storing it made every bug filer edit a file 22 classes share — a peer's \
         commit staled your number between deriving it and committing it.\n\n\
         Read live counts with `python3 scripts/probe-cluster-census.py`. The row carries what \
         no query can derive: spread, verdict, mechanism status.",
        rows.join("\n  ")
    );
}

/// Index rows carrying a cell past the `promotes to` column, as `(id, joined extra cells)`.
///
/// `| a | b | c | d |` splits on `|` into six pieces — a leading and a trailing empty, and the
/// four content cells. Anything longer is a fifth column. Deliberately positional rather than
/// looking for the word `mechanism`: two rows' `promotes to` prose legitimately contains it
/// (`IC-5` quotes a withdrawn *"mechanism owed"* clause, `IC-12` says the remedy is knowledge
/// rather than mechanism), so a word scan would red on correct rows and be deleted.
///
/// Pure over `text` so [`the_index_mechanism_scan_discriminates`] can feed it known answers.
fn index_rows_with_extra_cells(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        if !is_index_row(line) {
            continue;
        }
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        if cells.len() > 6 {
            let id = cells.get(1).copied().unwrap_or_default().to_owned();
            let extra = cells[5..cells.len() - 1].join(" | ");
            out.push((id, extra));
        }
    }
    out
}

/// The Index table stores no mechanism status — deleted 2026-09-13, for the `n` column's reason.
///
/// **Why deleted rather than gated.** The cell was a second copy of each entry's
/// `**Mechanism status:**` field, in the one file 23 classes share. Nothing read it:
/// [`parse_index_rows`] takes the slug cell and stops, [`parse_index_counts`] takes the cell after
/// it, and [`mechanism_statuses`] scans field lines. So it drifted with nothing to notice —
/// measured at deletion, comparing each cell's leading verdict word against its field's,
/// parentheticals ignored: **2 of 23 disagreed.** `IC-13` read `none yet` against a detector that
/// had shipped 2026-09-03 as `tests/result_caps.rs`; `IC-3`'s cell led with no verdict word at all.
/// `IC-4`'s own field had already recorded this exact drift on 2026-09-02, named it, and left it.
///
/// A gate comparing cell to field was the other candidate and is strictly worse: it compares
/// across two FILES, so a peer mid-way through a legitimate two-write edit reds it — the hazard
/// [`every_declared_class_has_an_index_row`] already has to explain in its failure text. Deleting
/// the copy makes the disagreement unrepresentable instead, which is `CLAUDE.md` § *Observer
/// Blindness* position 3: the correct path ends in a safe state.
///
/// **Vacuity.** An absence assertion, monotone under parser failure — an
/// [`index_rows_with_extra_cells`] that matched nothing passes forever. Two existing guards stand
/// against that and are reused rather than reimplemented: [`every_declared_class_has_an_index_row`]
/// asserts more than ten rows still parse off the same `| IC-` anchor, and
/// [`the_index_count_parser_discriminates`] proves that parser is not vacuous. The second assertion
/// here covers the other direction — a header that still advertises the column.
///
/// The fenced template block in the Index file carries no specimen `| IC-` row (verified at
/// deletion: 23 such lines for 23 classes), so no fence skip is needed. Adding a fenced example
/// row later would arm this gate silently — put it behind a leading space if you need one.
///
/// **This test and the hook read DIFFERENT TREES, and the divergence is the interesting part.**
/// `ledger_text()` reads the worktree; the hook defaults to `--source=index`. So while a
/// migration of this file is uncommitted, the author's own `cargo test` is green and every
/// peer's *commit* is refused — the author is the one party who cannot observe their own blast
/// radius. Measured 2026-09-13, on this rule's first day: the gate and the corpus edit were both
/// uncommitted, and because `scripts/pre-commit-run.sh` invokes the script from the WORKING TREE,
/// the rule was live for every session the instant it was saved. **A gate script edited in the
/// worktree has already shipped** — there is no commit boundary to reason about. Land this rule
/// and the corpus change in one commit, and until then expect to be the only one who sees green.
///
/// Mutation that must kill this: re-add a mechanism cell to any Index row, or the word to the
/// header.
#[test]
fn no_index_row_stores_a_mechanism() {
    let text = ledger_text();

    let extra = index_rows_with_extra_cells(&text);
    let rows: Vec<String> = extra
        .iter()
        .map(|(id, cell)| format!("{id} — Index row carries a fifth cell: `{cell}`"))
        .collect();
    assert!(
        rows.is_empty(),
        "the Index table stores mechanism status again:\n  {}\n\n\
         IF YOU EDITED THE ROSTER — delete the cell. That text belongs in the entry's own \
         `**Mechanism status:**` under `docs/trackers/issue-clusters/`, and is read back with \
         `python3 scripts/probe-cluster-census.py`, which renders it beside the verdict. The \
         column was deleted 2026-09-13 because nothing read it and it had drifted on 2 of 23 \
         rows.\n\n\
         IF YOU DID NOT TOUCH THAT FILE this is not your defect and the fix above is not yours \
         to make — a peer is mid-migration on a shared checkout. Ask them; the question has an \
         answer they can give:\n    \
         python3 bundled/file-provenance.py docs/trackers/issue-clusters.md",
        rows.join("\n  ")
    );

    let header = text
        .lines()
        .find(|l| l.starts_with("| id | class | slug"))
        .expect(
            "the Index table header moved — every parser here anchors on it, so they are now \
             asserting over a table nobody reads",
        );
    assert!(
        !header.contains("mechanism"),
        "the Index header still advertises a `mechanism` column: {header}\n\n\
         The rows may already be clean; a header alone is enough to invite the next editor to \
         refill it."
    );
}

/// The known-answer table for the two tests below.
///
/// A real `const`, not a copy in each test. [`the_ledger_parsers_agree_on_a_fixture`]'s doc
/// comment says its fixture "is [`the_bare_n_claim_parser_discriminates`]'s, deliberately" while
/// the two are in fact separate hand-maintained literals that nothing keeps in step — a shared
/// intent enforced by nobody. Sharing the binding is the cheap way not to repeat that.
///
/// Every row is a planted mutant-killer; the assertions name which mutation each one kills.
const INDEX_MECHANISM_FIXTURE: &str = "\
| id | class | slug | promotes to |
|---|---|---|---|
| IC-1 | fine | `alpha-slug` | `OB-1` — promoted |
| IC-2 | refilled | `beta-slug` | `OB-2` | none yet |
| IC-3 | two refilled | `gamma-slug` | not yet | partial | extra |
| IC-4 | prose | `delta-slug` | the remedy is knowledge rather than mechanism |
| IC-5 | quoted | `epsilon-slug` | the *\"mechanism owed\"* clause is withdrawn |
| note | a table row that is not an index row | `zeta-slug` | x | y |
";

/// Feeds [`index_rows_with_extra_cells`] a table whose answers are known, covering the ways a
/// looser parser goes wrong — and, in the last two rows, the way a STRICTER one does.
///
/// The `mechanism`-in-prose rows are the load-bearing fixture detail: they are why this parser
/// counts columns instead of scanning for the word. Delete them and a future rewrite to
/// `line.contains("mechanism")` looks correct, passes here, and reds the live ledger on `IC-5`
/// and `IC-12` — both of which say "mechanism" in their `promotes to` cell today, correctly.
#[test]
fn the_index_mechanism_scan_discriminates() {
    let got = index_rows_with_extra_cells(INDEX_MECHANISM_FIXTURE);
    let ids: Vec<&str> = got.iter().map(|(id, _)| id.as_str()).collect();

    assert_eq!(
        ids,
        vec!["IC-2", "IC-3"],
        "only rows with a cell past `promotes to` are findings; got {got:?}"
    );
    assert_eq!(
        got[0].1, "none yet",
        "the finding must quote the offending cell, so the refusal names what to delete"
    );
    assert_eq!(
        got[1].1, "partial | extra",
        "two extra cells join rather than reporting only the first — a row refilled twice is \
         still one row to fix"
    );

    // The direction a word-scan would get wrong. These rows are CORRECT and must not be findings.
    assert!(
        !ids.contains(&"IC-4") && !ids.contains(&"IC-5"),
        "a four-cell row whose `promotes to` prose contains the word `mechanism` is correct — \
         both shapes are live in the ledger today, and flagging them is how this gate gets \
         deleted: {got:?}"
    );

    // Non-`| IC-` lines are not rows, however many pipes they carry.
    assert!(
        !ids.contains(&"note"),
        "only `| IC-` lines are index rows; got {got:?}"
    );

    // The header arm, which the row scan cannot see.
    assert_eq!(
        INDEX_MECHANISM_FIXTURE
            .lines()
            .find(|l| l.starts_with("| id | class | slug"))
            .map(|l| l.contains("mechanism")),
        Some(false),
        "the fixture's header must be CLEAN, so the parity test below pins `header: null` \
         rather than a value — a fixture that failed both arms could not tell them apart"
    );
}

/// The hook script's column-count scan agrees with this one, on a fixture the corpus cannot reach.
///
/// Required by the porting contract in
/// `docs/issues/archive/2026-09-11-three-ledger-rules-are-tested-but-not-enforced-at-commit-time.md`:
/// *"Each ported rule owes its own discrimination test … a fixture with a known answer fed
/// through the PYTHON implementation, so a check that silently stops matching is not mistaken
/// for a clean corpus. A ported rule without one converts a Rust guard into a pair where one
/// half is decoration."*
///
/// **Why the live corpus cannot serve here, structurally rather than incidentally.** This rule
/// exists to keep a deleted column out, so a correct ledger yields zero findings forever. A
/// corpus-driven comparison is therefore two empty lists — green whether the Python scan works
/// or has been deleted outright. Compare with [`the_hook_script_agrees_on_the_cluster_parsers`],
/// which runs against the live worktree and today returns `declared: {}` and `claimed: []` for
/// exactly that reason: two of its three arms compare empty to empty. This fixture is the only
/// surface on which the Python side can be shown to return a non-empty answer.
///
/// Mutation that must kill this: change the Python's `len(cells) > 6` bound, drop its
/// `startswith("| IC-")` anchor, or make it scan for the word instead of counting columns.
#[test]
fn the_hook_script_agrees_on_the_index_mechanism_scan() {
    let mut child = Command::new("python3")
        .args([
            "scripts/pre-commit-ledger-counts.py",
            "--fixture-index-mechanism",
        ])
        .current_dir(repo_root())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("python3 failed to spawn");
    child
        .stdin
        .take()
        .expect("stdin piped")
        .write_all(INDEX_MECHANISM_FIXTURE.as_bytes())
        .expect("write fixture");
    let out = child.wait_with_output().expect("hook script failed");
    assert!(out.status.success(), "script exited non-zero");

    #[derive(serde::Deserialize)]
    struct Reply {
        extra: Vec<(String, String)>,
        header: Option<String>,
    }
    let theirs: Reply =
        serde_json::from_slice(&out.stdout).expect("script must emit a JSON object");

    assert_eq!(
        index_rows_with_extra_cells(INDEX_MECHANISM_FIXTURE),
        theirs.extra,
        "this gate and scripts/pre-commit-ledger-counts.py disagree about which Index rows carry \
         a cell past `promotes to`"
    );
    assert!(
        !theirs.extra.is_empty(),
        "the Python side returned nothing on a fixture with two planted findings — the check is \
         present but no longer matching, which on the live corpus is indistinguishable from a \
         clean ledger"
    );
    assert_eq!(
        theirs.header, None,
        "the fixture header is clean, so the Python header arm must return null; a value here \
         means it matches something it should not"
    );
}

/// Every declared class has an Index row — the emptiness guard for [`no_index_row_stores_a_count`].
///
/// If [`parse_index_rows`] matched nothing — a renamed column, a reformatted table, a slug cell
/// that stopped being backticked — [`no_index_row_stores_a_count`] would pass green forever on
/// an empty map. That is zero coverage wearing a passing test's clothes, the shape this ledger
/// tracks as `IC-16`, so it is guarded rather than assumed.
///
/// **The guard survived the 2026-09-02 inversion by changing which parser it uses, and that is
/// worth reading.** It used to prove presence *via* a parseable count, so removing the `n`
/// column reddened it — correctly. That red is what made the migration fail loud instead of
/// silently converting a real gate into a vacuous one: the count could not be deleted by
/// deleting cells, because this test refuses a table it can no longer read. It now runs over
/// [`parse_index_rows`], which reads the slug cell and no number.
///
/// **Measured, not argued.** Stripping the backticks off every slug cell — a one-line `sed` —
/// leaves the sibling passing and reds only this test, which then names every class.
///
/// **The count gate sees TRACKED files only, so a local green defers rather than clears.**
/// [`tracked_all_bug_files`] shells out to `git ls-files`, so a bug file that exists but has not
/// been `git add`ed is invisible while the ledger may already describe it — the pair agrees, the
/// test passes, and the disagreement surfaces at CI once the file is staged. That is deliberate:
/// an untracked file is a peer's in-flight work, and gating on it lets one session red another's
/// build. Reported from the receiving end by a peer session on 2026-09-01, who hit exactly this.
/// The failure text cannot say this, so it is said here.
///
/// **One sanctioned exception: `unclassified`.** Added 2026-09-02 (fix round 1, Plan 3 Task 2)
/// with a `**Slug:**`/`**Members:**` pair, so CHECK 2 (`scripts/pre-commit-ledger-counts.py`)
/// can track growth of the escape hatch the same way it tracks an `IC-N` class. It is not an
/// `IC-N` class, though: no numbered id, no promotion field, and — by the ledger's own stated
/// design ("a taxonomy decision, not a gate one", `docs/trackers/issue-clusters.md` § *Index*)
/// — deliberately no Index row. [`missing_index_rows`] excludes exactly this one slug;
/// [`missing_index_rows_exempts_only_unclassified`] proves the exclusion is that narrow.
#[test]
fn every_declared_class_has_an_index_row() {
    let valid = valid_slugs();
    let text = ledger_text();
    let rows = parse_index_rows(&text, &valid);

    let missing = missing_index_rows(&valid, &rows);
    assert!(
        missing.is_empty(),
        "these classes declare a `**Slug:**` but have no parseable Index row: {missing:?}\n\
             Either the row is absent, or its slug cell stopped being backticked.\n\n\
             On a SHARED CHECKOUT there is a third possibility, and it is not your defect: a peer \
             session is mid-write. An entry section and its Index row are two writes, so slugs that \
             are theirs and in flight appear here until the second one lands. This message cannot \
             tell the cases apart — `git diff HEAD -- docs/trackers/issue-clusters.md` can. Reported \
             twice in one afternoon by a peer who worked it out unaided."
    );
    assert!(
        rows.len() > 10,
        "only {} Index rows parsed — the table format moved, and `no_index_row_stores_a_count` \
             is now asserting emptiness over a table nobody can read, which it would pass",
        rows.len()
    );
}

/// `## IC-<digits> ` headings in the Index file — the twin of `index_class_sections` in
/// `scripts/pre-commit-ledger-counts.py`.
///
/// Takes the Index file's own text and never [`ledger_text`]'s concatenation: every class file
/// opens with its own `## IC-N —` heading, so the joined text matches once per class on a
/// perfectly healthy corpus. The Python side carries the same warning, because there the ledger
/// is already in hand and passing it is the easier mistake.
///
/// Extracted from [`the_index_file_holds_no_class_sections`] when the rule was ported to the
/// commit hook, so the corpus gate and [`the_index_section_scan_discriminates`] share one
/// derivation instead of two literals nothing keeps in step.
fn index_class_sections(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| {
            // `## IC-N — <the class…>` in the template is not a class section: the token grammar
            // is `[A-Z]{1,3}-\d+`, and `N` is not a digit. Requiring digits here is what keeps
            // the template from tripping this gate.
            //
            // `is_ascii_digit` rather than `is_numeric` is what keeps this agreeing with the
            // Python twin, whose `str.isdigit()` is true for `٣` and `²`.
            l.strip_prefix("## IC-")
                .and_then(|r| r.split_once(' '))
                .is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        })
        .collect()
}

/// The split's own regression guard, and the reason the two-step filing flow is a MECHANISM
/// rather than a note somebody has to remember.
///
/// `append_entry`'s `PendingSection` splices the new section into **the artifact's own file**
/// (`src/librarian/tools/append_entry.rs`), and the artifact at `docs/trackers/issue-clusters.md`
/// is now the Index. So filing a new class through the guarded path — which is the correct way
/// to allocate the id, and the only way to get a `## IC-N — <title>` heading whose shape
/// `link_scan` accepts as a definition — writes the section back into the file this split
/// emptied. The parent would silently re-accrete class sections, one per new class, until it
/// was a monolith again.
///
/// The flow is therefore: **append through the parent, then move the section to
/// `docs/trackers/issue-clusters/IC-N-<slug>.md`.** This test is what makes step 2
/// non-optional. Without it, step 2 is a policy aimed at whoever files the next class — and
/// this project's own record is that a trigger the model must notice is not a mechanism
/// (`skill-frictions:SKF-22`).
///
/// Deliberately NOT solved by declaring `entry_prefix: IC` in the per-class files: 23
/// co-declarers would raise `link_scan`'s `prefix_conflicts`, whose baseline is **4**
/// (`F`, `IC`, `T`, `W`; measured 2026-09-17 — this comment said 2 until then). That is
/// the tempting repair, and the instrument already rejects it. The real closure is a
/// target-file param on `append_entry`; filed separately.
///
/// Found by `codescout-dd` (sessionId `c45dd5ef`) reviewing the split before it landed — the
/// one claim in the plan that broke, and neither of the two the plan defended.
#[test]
fn the_index_file_holds_no_class_sections() {
    let text = std::fs::read_to_string(repo_root().join(LEDGER))
        .unwrap_or_else(|e| panic!("cannot read {LEDGER}: {e}"));
    let stray = index_class_sections(&text);
    assert!(
        stray.is_empty(),
        "{LEDGER} is the Index — class sections live in {LEDGER_DIR}/IC-N-<slug>.md.\n\
         Found {} section(s) that should have been moved:\n  {}\n\n\
         This is the expected state right after `append_entry` files a NEW class: the section \
         is spliced into the parent artifact's own file. Move it to its own file (the section \
         body verbatim, plus tracker frontmatter), leave the Index row behind, and commit both \
         together. Do NOT fix this by declaring `entry_prefix: IC` in the class file — that \
         raises link_scan's prefix_conflicts instead.",
        stray.len(),
        stray.join("\n  ")
    );
}

/// The known-answer input for the two tests below.
///
/// A real `const` shared by both, for the reason [`INDEX_MECHANISM_FIXTURE`] gives: two
/// hand-maintained literals with a shared intent are a shared intent enforced by nobody.
///
/// Every line is a planted mutant-killer, and the assertions name which mutation each one kills.
const INDEX_SECTION_FIXTURE: &str = "\
# Issue clusters — the Index
## IC-7 — a class section left behind in the parent
## IC-23 — two digits, which a single-character digit test would miss
## IC-N — <the class…>
## IC-٣ — an Arabic-indic digit
## IC-8
### IC-9 — a deeper heading is not a class section
prose mentioning ## IC-10 — mid-line
## Roster
";

/// Feeds [`index_class_sections`] headings whose answers are known.
///
/// **The live Index cannot serve here, structurally rather than incidentally.** This rule exists
/// to keep class sections OUT of that file, so a correct corpus yields zero findings forever and
/// [`the_index_file_holds_no_class_sections`] is an absence assertion pinned to an absence —
/// green whether the scan works or has been deleted outright. This fixture is the only surface on
/// which the scan can be shown to MATCH anything.
#[test]
fn the_index_section_scan_discriminates() {
    let got = index_class_sections(INDEX_SECTION_FIXTURE);

    assert_eq!(
        got,
        vec![
            "## IC-7 — a class section left behind in the parent",
            "## IC-23 — two digits, which a single-character digit test would miss",
        ],
        "only `## IC-<digits> ` headings are class sections; got {got:?}"
    );

    // The template placeholder, which lives in the real Index today. Requiring digits is the only
    // thing keeping it out — drop that and this gate reds on a clean corpus and gets deleted for it.
    assert!(
        !got.iter().any(|l| l.contains("<the class…>")),
        "`## IC-N — <the class…>` is the template, not a class section: {got:?}"
    );

    // `is_ascii_digit`, not `is_numeric`. Python's `str.isdigit()` is true for `٣`, so a port
    // written with `isdigit()` alone calls this line a finding while Rust does not — a
    // cross-language divergence invisible on every ASCII heading the corpus will ever contain.
    assert!(
        !got.iter().any(|l| l.contains("Arabic-indic")),
        "a non-ASCII digit is not an IC id: {got:?}"
    );

    // Heading-anchored, not substring. Kills a rewrite to `line.contains(\"## IC-\")`.
    assert!(
        !got.iter().any(|l| l.starts_with("prose")),
        "a mid-line mention is not a heading: {got:?}"
    );

    // `### ` is not `## `. Kills a rewrite that trims or normalises the line before matching.
    assert!(
        !got.iter().any(|l| l.starts_with("###")),
        "a deeper heading is not a class section: {got:?}"
    );

    // KNOWN BLIND SPOT, pinned deliberately rather than closed here: a titleless `## IC-8` is not
    // a finding, because both sides require the space separating id from title. Nothing writes
    // that shape — `append_entry` always emits `## IC-N — <title>` — so widening the rule is a
    // change to make on both sides at once. Pinned so that a widening cannot happen on one side
    // silently, which is the divergence this whole pair exists to prevent.
    assert!(
        !got.contains(&"## IC-8"),
        "a titleless heading is currently out of scope on BOTH sides: {got:?}"
    );
}

/// The hook script's section scan agrees with this one, on a fixture the corpus cannot reach.
///
/// Required by the porting contract in
/// `docs/issues/archive/2026-09-11-three-ledger-rules-are-tested-but-not-enforced-at-commit-time.md`:
/// *"Each ported rule owes its own discrimination test … a fixture with a known answer fed
/// through the PYTHON implementation, so a check that silently stops matching is not mistaken for
/// a clean corpus. A ported rule without one converts a Rust guard into a pair where one half is
/// decoration."*
///
/// Mutation that must kill this: in the Python, drop the `isascii()` beside `isdigit()`, drop the
/// `startswith("## IC-")` anchor, feed it `read_ledger()` instead of the Index file, or require
/// no space after the id.
#[test]
fn the_hook_script_agrees_on_the_index_section_scan() {
    let mut child = Command::new("python3")
        .args([
            "scripts/pre-commit-ledger-counts.py",
            "--fixture-index-sections",
        ])
        .current_dir(repo_root())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("python3 failed to spawn");
    child
        .stdin
        .take()
        .expect("stdin piped")
        .write_all(INDEX_SECTION_FIXTURE.as_bytes())
        .expect("write fixture");
    let out = child.wait_with_output().expect("hook script failed");
    assert!(out.status.success(), "script exited non-zero");

    let theirs: Vec<String> =
        serde_json::from_slice(&out.stdout).expect("script must emit a JSON array of strings");

    assert_eq!(
        index_class_sections(INDEX_SECTION_FIXTURE),
        theirs,
        "this gate and scripts/pre-commit-ledger-counts.py disagree about which Index headings are \
         class sections"
    );
    assert!(
        !theirs.is_empty(),
        "the Python side returned nothing on a fixture with two planted findings — the check is \
         present but no longer matching, which on the live corpus is indistinguishable from a \
         clean Index"
    );
}

/// The hook script reads stdin as UTF-8 whatever the locale says.
///
/// **Every other fixture test here is a Linux-only measurement of a cross-platform parser.**
/// `sys.stdin` takes its encoding from the locale — UTF-8 here, cp1252 on Windows — so the two
/// derivations can agree about every rule and still disagree about the bytes one of them was
/// handed. Measured 2026-09-14 (run 34825264309): an unreconfigured stdin gave the Python side
/// `â€”` where the file holds `—`, reddening [`the_hook_script_agrees_on_the_index_section_scan`]
/// and `the_hook_script_agrees_on_the_mechanism_basis_scan` on all three windows-latest lanes
/// while every Linux lane stayed green. A silent mis-parse, never an error.
///
/// `PYTHONIOENCODING` sets the std-stream encoding on every platform, so the Windows read is
/// reproducible from the local gate and this guard no longer waits for a push to fire.
///
/// Mutation that must kill this: delete the `reconfigure(encoding="utf-8")` loop at the top of
/// `scripts/pre-commit-ledger-counts.py`.
#[test]
fn the_hook_script_reads_stdin_as_utf8_whatever_the_locale_says() {
    // Load-bearing precondition, asserted rather than trusted: under cp1252 an all-ASCII fixture
    // round-trips perfectly, so an ASCII-ifying tidy-up of INDEX_SECTION_FIXTURE would leave this
    // test green and no longer discriminating — the one change no assertion below can catch.
    assert!(
        !INDEX_SECTION_FIXTURE.is_ascii(),
        "this test measures nothing unless the fixture carries non-ASCII; INDEX_SECTION_FIXTURE \
         must keep its em dashes and its `٣`"
    );

    let mut child = Command::new("python3")
        .args([
            "scripts/pre-commit-ledger-counts.py",
            "--fixture-index-sections",
        ])
        .current_dir(repo_root())
        .env("PYTHONIOENCODING", "cp1252")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("python3 failed to spawn");
    child
        .stdin
        .take()
        .expect("stdin piped")
        .write_all(INDEX_SECTION_FIXTURE.as_bytes())
        .expect("write fixture");
    let out = child.wait_with_output().expect("hook script failed");
    assert!(out.status.success(), "script exited non-zero");

    let theirs: Vec<String> =
        serde_json::from_slice(&out.stdout).expect("script must emit a JSON array of strings");
    assert_eq!(
        index_class_sections(INDEX_SECTION_FIXTURE),
        theirs,
        "under a non-UTF-8 locale the hook must still read stdin as UTF-8 — a mismatch here is \
         mojibake in the transport, not a disagreement about the rule"
    );
}

/// The row parser reads the right cell, and only real rows.
///
/// Feeds a table whose answers are known, covering the two ways a looser parser goes wrong:
/// taking any numeric cell in the row (`42` sits one column past the count), and treating a
/// non-`IC-` line that happens to mention a slug as a row.
#[test]
fn the_index_count_parser_discriminates() {
    let valid: BTreeSet<String> = ["alpha-slug", "beta-slug", "gamma-slug"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let table = "\
| id | class | slug | n | promotes to | mechanism |
|---|---|---|---:|---|---|
| IC-1 | some class | `alpha-slug` | 7 | 42 | none yet |
| IC-2 | another | `beta-slug` | 0 | not yet | **10 share one layer** (of 14) |
| note | prose naming `gamma-slug` | 99 | 99 | | |
";
    let got = parse_index_counts(table, &valid);

    assert_eq!(
        got.get("alpha-slug"),
        Some(&7),
        "must read the cell immediately after the slug, not any number in the row"
    );
    assert_eq!(
        got.get("beta-slug"),
        Some(&0),
        "a zero-membership class is a real row — skipping it would hide a class whose members \
         all moved away"
    );
    assert_eq!(
        got.get("gamma-slug"),
        None,
        "only `| IC-` lines are rows; prose naming a slug must not define a count"
    );
    assert_eq!(got.len(), 2);
}

/// The `unclassified` exemption in [`missing_index_rows`] is narrow: it excuses exactly that
/// one slug, not "any slug missing a row." A real class missing its Index row must still be
/// reported — otherwise a typo'd or deleted IC-N row would silently stop being caught, which
/// is the exact defect [`every_declared_class_has_an_index_row`] exists to guard against.
#[test]
fn missing_index_rows_exempts_only_unclassified() {
    let valid: BTreeSet<String> = ["unclassified", "some-real-class"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let rows: BTreeSet<String> = BTreeSet::new(); // neither slug has a row

    let missing = missing_index_rows(&valid, &rows);
    assert_eq!(
        missing,
        vec!["some-real-class".to_owned()],
        "`unclassified` must be exempt (it has no IC-N row by design); `some-real-class` \
             must still be reported missing, or the guard has gone vacuous"
    );
}

/// The known-answer input for [`the_hook_script_agrees_on_the_index_row_scan`].
///
/// A mini-ledger — its own `**Slug:**` declarations plus an Index table — so `valid` is derived
/// from the fixture rather than the live corpus, and the expected answers are fixed rather than
/// moving with the ledger. Note the two grammars: a declaration is `` `cluster/<slug>` `` and an
/// Index row carries the BARE slug, which is why [`valid_slugs_from`] and [`parse_index_rows`]
/// cannot share a matcher.
///
/// Every row is a planted mutant-killer; the assertions name which mutation each one kills.
const INDEX_ROW_FIXTURE: &str = "\
**Slug:** `cluster/alpha-slug`
**Slug:** `cluster/beta-slug`
**Slug:** `cluster/gamma-slug`
**Slug:** `cluster/unclassified`

| id | class | slug | promotes to |
|---|---|---|---|
| IC-1 | has a row | `alpha-slug` | — |
| IC-2 | slug cell lost its backticks | beta-slug | — |
| IC-3 | a non-slug backtick stands first | `not-a-slug` | `gamma-slug` |
| note | prose naming `beta-slug` | | |
";

/// The hook script's count-free row scan agrees with this one, on a fixture the corpus cannot reach.
///
/// Required by the porting contract in
/// `docs/issues/archive/2026-09-11-three-ledger-rules-are-tested-but-not-enforced-at-commit-time.md`.
///
/// **This also closes a gap that predates the port.** [`the_index_count_parser_discriminates`] is
/// named for [`parse_index_rows`] and in fact exercises [`parse_index_counts`], so until now the
/// count-free parser had no fixture on either side — only the live corpus, where it returns 23
/// rows whether it reads the slug cell or merely something backticked.
///
/// **The known-answer assertions are the load-bearing half, not the agreement one.** Two
/// implementations that broke the same way would agree with each other perfectly; only the fixed
/// expectations below can tell that apart, which is why they are asserted against `theirs` rather
/// than against a value this file computes.
#[test]
fn the_hook_script_agrees_on_the_index_row_scan() {
    let mut child = Command::new("python3")
        .args([
            "scripts/pre-commit-ledger-counts.py",
            "--fixture-index-rows",
        ])
        .current_dir(repo_root())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("python3 failed to spawn");
    child
        .stdin
        .take()
        .expect("stdin piped")
        .write_all(INDEX_ROW_FIXTURE.as_bytes())
        .expect("write fixture");
    let out = child.wait_with_output().expect("hook script failed");
    assert!(out.status.success(), "script exited non-zero");

    #[derive(serde::Deserialize)]
    struct Reply {
        rows: Vec<String>,
        missing: Vec<String>,
    }
    let theirs: Reply =
        serde_json::from_slice(&out.stdout).expect("script must emit a JSON object");

    let valid = valid_slugs_from(INDEX_ROW_FIXTURE);
    let mine_rows: Vec<String> = parse_index_rows(INDEX_ROW_FIXTURE, &valid)
        .into_iter()
        .collect();
    let mine_missing = missing_index_rows(&valid, &parse_index_rows(INDEX_ROW_FIXTURE, &valid));

    assert_eq!(
        mine_rows, theirs.rows,
        "this gate and scripts/pre-commit-ledger-counts.py disagree about which slugs have an \
         Index row"
    );
    assert_eq!(
        mine_missing, theirs.missing,
        "this gate and scripts/pre-commit-ledger-counts.py disagree about which declared slugs \
         are missing one"
    );

    // `IC-2`'s slug cell lost its backticks, and the `note` line names it in prose. A parser that
    // accepted bare cells, or that treated any pipe-table line as a row, would call `beta-slug`
    // present and report NOTHING missing — the shape this rule exists to catch, reported clean.
    assert_eq!(
        theirs.rows,
        vec!["alpha-slug", "gamma-slug"],
        "an unbackticked slug cell is not a row, and a `note` line naming a slug is not one either"
    );
    assert_eq!(
        theirs.missing,
        vec!["beta-slug"],
        "beta-slug is declared and has no parseable row, so it must be reported missing"
    );

    // `IC-3` carries a backticked non-slug in the cell BEFORE the real one. A parser that stopped
    // at the first backtick would drop the row and call `gamma-slug` missing.
    assert!(
        theirs.rows.contains(&"gamma-slug".to_owned()),
        "the scan must read past a backticked cell that is not a known slug: {:?}",
        theirs.rows
    );

    // The exemption, on the Python side this time. `unclassified` is declared here and has no row.
    assert!(
        !theirs.missing.contains(&"unclassified".to_owned()),
        "`unclassified` has no Index row by design and must stay exempt in BOTH implementations: \
         {:?}",
        theirs.missing
    );
}

/// The count scan must actually reach the archive.
///
/// [`actual_counts`] walks a different population from the tag gate, so it needs its own positive
/// control. A filter that silently excluded `archive/` would make every count read low, and the
/// comparison would then demand the ledger be rewritten *wrong*.
#[test]
fn the_count_scan_reaches_the_archive() {
    let files = tracked_all_bug_files();
    let archived = files.iter().filter(|f| f.contains("/archive/")).count();
    assert!(
        archived > 100,
        "expected the archive inside the count population; found {archived} archived files — \
         the scan is looking in the wrong place"
    );
    assert!(
        files.len() > tracked_open_bug_files().len(),
        "the count population must be strictly wider than the open-corpus gate's"
    );
}

// ---------------------------------------------------------------------------
// Rule parity — the hook enforces a DECLARED subset, and the subset is closed
// ---------------------------------------------------------------------------

/// Rules enforced in BOTH places: a `#[test]` here and a check in
/// `scripts/pre-commit-ledger-counts.py`.
///
/// **Why this list exists rather than a comparison of the two implementations.** The hook is a
/// deliberate re-derivation — a `cargo` invocation in the commit path costs ~7s and blocks
/// unboundedly on the shared `target/` lock — and until 2026-09-11 the only thing pinning the
/// two together was [`the_hook_script_agrees_on_the_cluster_parsers`], which compares
/// `parse_index_counts` and `cluster_tags`. That is **parser** parity. Nothing compared the
/// **rule sets**, so a rule added here was under no obligation to appear in the hook and its
/// absence was reported by nothing: the one-tag rule was missing for months, and a commit adding
/// a second cluster tag passed the commit path and redded the shared gate for every other
/// session in the checkout.
/// (`docs/issues/archive/2026-09-09-the-pre-commit-cluster-hook-enforces-a-subset-of-the-gate-it-mirrors.md`)
///
/// The ids are **test names**, not neutral rule ids, so neither side needs a translation table —
/// the surface that would itself drift.
const HOOK_OWED: &[&str] = &[
    "every_declared_class_has_an_index_row",
    "every_open_bug_file_declares_one_known_defect_class",
    "no_class_field_states_a_bare_n",
    "no_index_row_stores_a_count",
    "no_index_row_stores_a_mechanism",
    "no_mechanism_status_falsifier_is_violated",
    "no_mechanism_status_is_a_bare_verdict",
    "the_index_file_holds_no_class_sections",
];

/// Rules the hook enforces that CANNOT be a test here, with the reason it cannot.
///
/// Equality rather than subset is what makes [`the_hook_enforces_every_rule_it_declares`] bite in
/// both directions: without this list, a rule silently DELETED from the hook would leave a
/// smaller set that a subset check still accepts.
const HOOK_ONLY: &[(&str, &str)] = &[(
    "a_class_gaining_a_member_names_it",
    "compares the INDEX against HEAD; a working-tree test cannot pose that question, which is \
     the whole reason a hook exists beside this file",
)];

/// Every other `#[test]` in this file, and why a commit hook does not owe it.
///
/// **The reason is the forcing function, and that is the design.** The rule this file's own hook
/// records about itself — a gate that merely demands a line CHANGE is satisfied by a trailing
/// space — applies here too: what stops the next rule diverging is not this list existing but
/// that [`every_cluster_rule_is_hook_owed_or_exempt`] refuses a test absent from both lists, so
/// whoever adds one must write down which side owes it.
///
/// Three entries read `OWED, not yet implemented` and name a bug file. They are a declared
/// divergence rather than a judgement that the hook does not owe them — the distinction matters,
/// because an "exempt" entry closes the question and these do not.
const NOT_HOOK_OWED: &[(&str, &str)] = &[
    (
        "a_falsifier_would_have_flipped_on_the_original_stale_field",
        "replays the incident that motivated the falsifier rule on fixture trees; proves the \
         hook-owed rule can flip on the case it exists for, and is not itself a rule",
    ),
    (
        "the_mechanism_falsifier_scan_discriminates",
        "vacuity guard for the falsifier scan, the glob and the evaluation; the live ledger \
         holds one correct migrated field, so only this fixture can show a non-empty answer",
    ),
    (
        "the_hook_script_agrees_on_the_mechanism_falsifier_scan",
        "a test OF the hook rather than a rule it owes; feeds one document and one tree \
         through both implementations of the falsifier scan and evaluation",
    ),
    (
        "a_cluster_slug_in_prose_is_not_a_declaration",
        "exercises the slug parser against a fixture; the hook shares no code path with it",
    ),
    (
        "a_repo_path_renders_posix_even_when_the_platform_flavour_is_windows",
        "drives the hook's own path renderer through a foreign flavour — a test OF the hook, \
         not a rule the hook enforces",
    ),
    (
        "actual_counts_reads_the_index_not_the_worktree",
        "positive control for the index-vs-worktree bug fix; proves a substrate property of \
         actual_counts_at, not a rule the hook enforces on a commit",
    ),
    (
        "both_yaml_tag_styles_are_read",
        "parser coverage for `cluster_tags`; the invariant it supports is the one-tag rule, \
         which IS hook-owed",
    ),
    (
        "every_cluster_rule_is_hook_owed_or_exempt",
        "asserts about this file's own declarations; the hook has nothing to compare",
    ),
    (
        "ledger_text_at_reads_the_index_not_the_worktree",
        "positive control for the index-vs-worktree bug fix; proves a substrate property of \
         ledger_text_at, not a rule the hook enforces on a commit",
    ),
    (
        "ls_files_index_stages_collapse_to_one_path_per_file",
        "pins the dedup both sides share; a defect inside it makes both agree, so it is a \
         property of the shared helper rather than a rule",
    ),
    (
        "missing_index_rows_exempts_only_unclassified",
        "discrimination guard proving the exemption in `every_declared_class_has_an_index_row` \
         is that narrow",
    ),
    (
        "the_bare_n_claim_parser_discriminates",
        "feeds `parse_bare_n_claims` a fixture with known answers; proves the parser behind a \
         hook-owed rule is not vacuous, and is not itself a rule",
    ),
    (
        "the_cluster_scan_discriminates",
        "proves the tag scan can return every verdict, so the one-tag rule is not decoration",
    ),
    (
        "the_count_scan_reaches_the_archive",
        "a scope property of `actual_counts`, not an invariant a commit can violate",
    ),
    (
        "the_growth_refusal_names_the_file_that_defines_the_class",
        "asserts where the hook's refusal SENDS the reader — remedy text, which by construction \
         the hook cannot check about itself",
    ),
    (
        "the_hook_enforces_every_rule_it_declares",
        "is the rule-parity comparison; asking the hook to enforce it is circular",
    ),
    (
        "an_unrecognised_flag_is_refused_by_name_not_silently_ignored",
        "a test OF the hook's own CLI argument parsing, not a ledger/content rule it enforces \
         against a commit; there is no HOOK_RULES entry for \"refuse your own unknown flags\"",
    ),
    (
        "the_hook_script_agrees_on_both_yaml_tag_styles",
        "cross-language parser parity over stdin; a test OF the hook",
    ),
    (
        "the_hook_script_agrees_on_the_cluster_parsers",
        "cross-language parser parity over the live corpus; a test OF the hook",
    ),
    (
        "the_hook_script_decodes_git_output_itself_never_through_the_locale",
        "asserts the hook script never lets subprocess decode git output; a test OF the hook",
    ),
    (
        "the_hook_script_agrees_on_the_index_mechanism_scan",
        "cross-language parser parity over a fixture; a test OF the hook, and the only surface \
         where the Python column-count scan can return a non-empty answer",
    ),
    (
        "the_hook_script_agrees_on_the_mechanism_basis_scan",
        "a test OF the hook rather than a rule it owes; feeds one document through both \
         implementations of the mechanism scan and its basis predicate",
    ),
    (
        "the_hook_script_agrees_on_the_index_row_scan",
        "a test OF the hook rather than a rule it owes; feeds one mini-ledger through both \
         implementations of the count-free row scan",
    ),
    (
        "the_index_section_scan_discriminates",
        "vacuity guard for the class-section scan; the live Index holds none by construction, so \
         this fixture is the only surface on which the scan can be shown to match",
    ),
    (
        "the_hook_script_agrees_on_the_index_section_scan",
        "a test OF the hook rather than a rule it owes; feeds one fixture through both \
         implementations of the class-section scan",
    ),
    (
        "the_hook_script_reads_stdin_as_utf8_whatever_the_locale_says",
        "a test OF the hook rather than a rule it owes; drives its stdin under a non-UTF-8 \
         locale, which is a transport property of the script and not a shape any ledger rule \
         can express",
    ),
    (
        "the_index_mechanism_scan_discriminates",
        "vacuity guard for the column-count scan; also pins that a four-cell row whose prose \
         mentions the deleted column is NOT a finding, which is the direction a word-scan \
         rewrite would get wrong",
    ),
    (
        "an_index_row_may_carry_its_class_id_behind_a_link",
        "pins the Rust row anchor on a linked class id; the Python mirror is read through the \
         parity tests and `tests/pre-commit-ledger-growth.sh`",
    ),
    (
        "the_index_count_parser_discriminates",
        "feeds the row parser a fixture with known answers; supports a hook-owed rule without \
         being one",
    ),
    (
        "the_ledger_parsers_agree_on_a_fixture",
        "cross-language parser parity over a synthetic ledger; a test OF the hook",
    ),
    (
        "the_mechanism_basis_scan_discriminates",
        "vacuity guard for the mechanism-status scan",
    ),
    (
        "the_scan_actually_reads_files",
        "proves the population is non-empty, so the one-tag rule cannot pass by finding nothing",
    ),
    (
        "the_slug_set_excludes_the_template_placeholder",
        "parser coverage for `valid_slugs`; the ledger's own template is not a class",
    ),
];

/// Every `#[test]` function name in this file, read from its own source.
///
/// Reading the file rather than enumerating by hand is the point: a hand-written population is
/// exactly the thing that goes stale, and the defect this whole section exists for is a rule
/// added on one side and noticed by nobody.
fn declared_test_names() -> BTreeSet<String> {
    let src = std::fs::read_to_string(repo_root().join("tests/issue_clusters.rs"))
        .expect("this file must be readable — it is its own population");
    // The attribute on its own line, which is how every test here is written. No self-match
    // hazard: the occurrences of this token inside this function are all mid-line, and the
    // comparison is against the TRIMMED whole line.
    let mut out = BTreeSet::new();
    let mut armed = false;
    for line in src.lines() {
        let t = line.trim();
        if t == "#[test]" {
            armed = true;
            continue;
        }
        if armed {
            if let Some(rest) = t.strip_prefix("fn ") {
                out.insert(rest.split('(').next().unwrap_or_default().trim().to_owned());
            }
            armed = false;
        }
    }
    out
}

/// Every test in this file is declared hook-owed or exempt, and every declared name is real.
///
/// **This is the mechanism; [`HOOK_OWED`] is only its input.** A list of hook-owed rules that a
/// person maintains beside the tests reproduces the original defect one level up — add a test,
/// forget the list, and the divergence is unguarded again with nothing reporting it. Requiring
/// every test to appear in exactly one list makes the classification unskippable, on the same
/// shape as `every_declared_feature_has_a_lane_or_a_reason` in `tests/feature_lanes.rs`.
///
/// The phantom check is what makes a RENAME loud: a declared name that resolves to no test
/// would otherwise sit in the exempt list forever, exempting a rule that no longer exists while
/// its successor goes unclassified.
///
/// Mutation that must kill this: delete any entry from [`NOT_HOOK_OWED`], or rename any test
/// without moving its entry.
#[test]
fn every_cluster_rule_is_hook_owed_or_exempt() {
    let tests = declared_test_names();
    assert!(
        tests.len() > 15,
        "the scan found {} tests in this file — it has parsed almost nothing, and every \
         assertion below would pass vacuously. Check the `#[test]` line shape.",
        tests.len()
    );

    let owed: BTreeSet<String> = HOOK_OWED.iter().map(|s| (*s).to_owned()).collect();
    let exempt: BTreeSet<String> = NOT_HOOK_OWED.iter().map(|(n, _)| (*n).to_owned()).collect();
    assert!(
        !owed.is_empty() && !exempt.is_empty(),
        "both lists must be non-empty"
    );

    let both: Vec<&String> = owed.intersection(&exempt).collect();
    assert!(
        both.is_empty(),
        "declared both hook-owed and exempt — the classification must be a partition: {both:?}"
    );

    let phantom: Vec<&String> = owed
        .union(&exempt)
        .filter(|n| !tests.contains(*n))
        .collect();
    assert!(
        phantom.is_empty(),
        "declared names that resolve to no `#[test]` in this file — a rename left its entry \
         behind, which exempts a rule that no longer exists while its successor goes \
         unclassified: {phantom:?}"
    );

    let unclassified: Vec<&String> = tests
        .difference(&owed)
        .filter(|n| !exempt.contains(*n))
        .collect();
    assert!(
        unclassified.is_empty(),
        "these tests are in neither HOOK_OWED nor NOT_HOOK_OWED:\n  {}\n\n\
         Decide which side owes the rule. If `scripts/pre-commit-ledger-counts.py` must also \
         enforce it, add the check there and the name to HOOK_OWED and to the script's \
         HOOK_RULES. If a commit hook does not owe it — parser coverage, a vacuity guard, a \
         test OF the hook — add it to NOT_HOOK_OWED with the reason. Writing the reason is the \
         forcing function; this list existing is not.",
        unclassified
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n  ")
    );

    let thin: Vec<&str> = NOT_HOOK_OWED
        .iter()
        .chain(HOOK_ONLY.iter())
        .filter(|(_, why)| why.split_whitespace().count() < 5)
        .map(|(n, _)| *n)
        .collect();
    assert!(
        thin.is_empty(),
        "exemptions need a reason a reader can weigh, not a placeholder: {thin:?}"
    );
}

/// The hook's declared rule set equals this file's declaration of it.
///
/// Compares against `--rules`, which the script PRINTS from its own `HOOK_RULES` constant. A
/// test that instead scraped the script for check blocks would be asserting about its own
/// re-implementation of that file's structure — indistinguishable from coverage until you break
/// the thing that ships.
///
/// **What this does and does not buy.** It proves the two sides agree on WHICH rules the hook
/// carries, so a rule added here and not there reds. It does not prove the hook's implementation
/// of a rule matches this file's — that is
/// [`the_hook_script_agrees_on_the_cluster_parsers`]'s job for the shared parsers, and for the
/// one-tag rule it is the four refusal arms both sides emit in the same words.
///
/// Mutation that must kill this: remove any id from the script's `HOOK_RULES`, or add one to
/// [`HOOK_OWED`] without implementing it in the script.
#[test]
fn the_hook_enforces_every_rule_it_declares() {
    let out = Command::new("python3")
        .args(["scripts/pre-commit-ledger-counts.py", "--rules"])
        .current_dir(repo_root())
        .output()
        .expect("python3 failed to run — the hook script needs it, so this gate does too");
    assert!(
        out.status.success(),
        "hook script --rules exited {:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );

    let theirs: BTreeSet<String> =
        serde_json::from_slice(&out.stdout).expect("--rules must emit a JSON array of strings");

    let mine: BTreeSet<String> = HOOK_OWED
        .iter()
        .map(|s| (*s).to_owned())
        .chain(HOOK_ONLY.iter().map(|(n, _)| (*n).to_owned()))
        .collect();

    assert_eq!(
        mine, theirs,
        "the rule sets have diverged.\n\
         Declared here (HOOK_OWED + HOOK_ONLY) vs declared by \
         scripts/pre-commit-ledger-counts.py (HOOK_RULES).\n\
         A rule enforced by only one side is the defect this pair exists to catch: the gate \
         reds for every session in the checkout while the commit path lets it through.\n\
         Reproduce: python3 scripts/pre-commit-ledger-counts.py --rules"
    );
}

/// A caller-supplied flag that matches no arm in the elif chain must be refused, not silently
/// ignored. Before the fix, `main()`'s argument loop has no trailing `else`: an unrecognized
/// flag falls through with no error, and execution proceeds into the real check suite as though
/// no flag had been passed at all -- so the exit code silently depends on unrelated ambient
/// ledger state instead of naming the mistyped flag.
///
/// `--fixture-ledgre` is a plausible typo of the real `--fixture-ledger` (transposed letters),
/// chosen because that shape is exactly the failure mode the bug names: a caller expecting a
/// fixture's stdin-driven JSON response instead silently gets the real commit-time check, whose
/// success or failure has nothing to do with the flag at all.
///
/// Mutation that must kill this: delete the trailing `else` arm (or its `raise SystemExit`),
/// restoring the silent fallthrough.
#[test]
fn an_unrecognised_flag_is_refused_by_name_not_silently_ignored() {
    let out = Command::new("python3")
        .args(["scripts/pre-commit-ledger-counts.py", "--fixture-ledgre"])
        .current_dir(repo_root())
        .output()
        .expect("python3 failed to run — the hook script needs it, so this gate does too");

    assert!(
        !out.status.success(),
        "an unrecognised flag must not exit success -- it silently ran the real check suite \
         instead of naming the mistake. stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("--fixture-ledgre"),
        "the refusal must name the flag that was actually passed, not a generic message: {stderr}"
    );
}
