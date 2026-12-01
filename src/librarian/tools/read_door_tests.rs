//! The read door's layout table: every librarian site that reads the CONTENT of a file a
//! repository or the catalog names, run over one set of layouts, with one verdict per layout.
//!
//! The invariant under test is stated once, in `crate::librarian::read_door`: the librarian hands
//! the bytes of a file that a repository or the catalog names (to a caller, to the chunk table or
//! to an embedder) only if the file, AS OPENED, lies inside the root `util::door_root` names for
//! its spelling and is not on the read deny-list; with no root to name, only if its spelling
//! crosses no symbolic link at all.
//!
//! How to read the table. Every layout plants the same marker in a target file (`x.md`) and spells it
//! from a project. Each SITE is an adapter
//! that drives one production read path and answers one question: did the marker come out (to a
//! caller, the chunk table or the embedder)? A layout's verdict is ADMIT (it must come out of every
//! site), REFUSE (it must come out of none) or NO BYTES (nothing to read). The table asserts:
//!
//! 1. every read site gives the layout's verdict, so the sites agree with each other;
//! 2. the verdict agrees with the WRITE door's containment answer for the same spelling
//!    (`refuse_catalogued_path_outside_repo`), on every layout marked comparable, so the
//!    librarian reads only where it would write;
//! 3. the read-modify-write site (`doc(update)`) reads only what both doors admit: the full write
//!    door (leaf rule included) and the read door. That is the one place a read verdict and a
//!    write verdict differ on purpose: an in-repo leaf link is readable and never written through.
//!
//! Sites that emit no content (a hash, a count, a boolean) cannot show a marker; they are held
//! to the door by the source gate in `read_door.rs` instead, and the module doc there lists them.
//!
//! Unix only: links. The deny-list rows need `$HOME`, which a test must not mutate
//! (`docs/conventions/test-env-isolation.md`), so they run in a child process with `HOME` set for
//! the child only (`deny_listed_target_inside_a_managed_root_reaches_no_read_site`).
#![cfg(unix)]

use super::{context, doctor, find, get, link_scan, TestToolContextBuilder, ToolContext};
use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
use crate::librarian::catalog::{artifact, augmentation, Catalog};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Lowercase letters only, so the `requirements` site (which echoes `[a-z-]+` values) can carry it.
const MARK: &str = "fakekeymarker";

/// The target's text. Every content-echoing site has something to echo: a frontmatter `id`
/// (doctor), an entry section (context's entry anchor), a nested heading (update's guard), a
/// declared tag value (requirements), a link target (link_scan) and an external id (doctor's
/// external authority).
fn doc_text() -> String {
    format!(
        "---\nid: {MARK}\nunverified: {MARK} caveat\n---\n\n# {MARK} title\n\n## T-1 — {MARK} entry\n\n{MARK} body line\n\n\
         - `cluster/{MARK}`\n\n[link]({MARK}.md) and {MARK}:T-1\n\nTC-1\n\n## A\n\n### {MARK} nested\n\ntext\n"
    )
}

/// Write the target into `dir`.
fn target(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("x.md"), doc_text()).unwrap();
}

fn git(dir: &Path) {
    std::fs::create_dir_all(dir.join(".git")).unwrap();
}

fn ln(target: impl AsRef<Path>, link: &Path) {
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(target, link).unwrap();
}

/// One built layout.
pub(super) struct Fx {
    /// The active project `(abs_path, git_root)`; `None` = no managed root at all.
    project: Option<(PathBuf, PathBuf)>,
    /// What the walk indexes.
    walk_root: PathBuf,
    /// The spelled paths of the two targets.
    md: PathBuf,
    /// A `force_include` pattern, written to `<walk_root>/.codescout/project.toml`, for a layout
    /// the main walk cannot reach (it never descends a directory link).
    force_include: Option<&'static str>,
}

impl Fx {
    fn base_dir(&self) -> PathBuf {
        self.project
            .as_ref()
            .map(|(p, _)| p.clone())
            .unwrap_or_else(|| self.walk_root.clone())
    }
    fn rel(&self, p: &Path) -> String {
        p.strip_prefix(self.base_dir())
            .unwrap()
            .to_string_lossy()
            .into_owned()
    }
    fn roots(&self) -> Vec<PathBuf> {
        match &self.project {
            Some((p, g)) => {
                let mut v = vec![g.clone()];
                if p != g {
                    v.push(p.clone());
                }
                v
            }
            None => Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Admit,
    Refuse,
    NoBytes,
}

pub(super) struct Layout {
    pub(super) name: &'static str,
    pub(super) verdict: Verdict,
    /// Does the write door's containment answer have to equal this read verdict? `false` only
    /// where the difference is the design (stated in `why_not_comparable`).
    pub(super) comparable: bool,
    pub(super) why_not_comparable: &'static str,
    /// Sites that cannot observe this layout, with the reason.
    pub(super) skip: &'static [(&'static str, &'static str)],
    pub(super) build: fn(&Path) -> Fx,
}

fn project(base: &Path) -> PathBuf {
    let p = base.join("p");
    git(&p);
    p
}

fn fx(p: &Path, md_dir: &Path, force_include: Option<&'static str>) -> Fx {
    Fx {
        project: Some((p.to_path_buf(), p.to_path_buf())),
        walk_root: p.to_path_buf(),
        md: md_dir.join("x.md"),
        force_include,
    }
}

const WALK_DUP: (&str, &str) = (
    "walk",
    "the walk skips a link that resolves inside the walk root as a second NAME for a file it \
     reaches by its real path (indexer `is_symlink` block), before the door is asked",
);

const LINK_SPELLING: (&str, &str) = (
    "link_scan",
    "the derived index lists a file by its real path, so a link spelling inside the repository is \
     no document of it and the report cannot name it; the target is reported as its own file",
);

/// With no active project `link_scan` and `doctor` refuse the call (E7e-5), so they read nothing.
const NO_PROJECT: &[(&str, &str)] = &[
    ("link_scan", "no active project: link_scan refuses the call"),
    ("doctor", "no active project: doctor refuses the call"),
];

/// Sites that build a relative spelling from the layout (`Fx::rel`), which is lossy for a
/// non-UTF-8 name, so what they would read is not the layout's file; and the site that returns
/// STORED text for a seeded row, which for a lossy stored path is judged by the reindex, not at
/// read time (review round 3, R3-6: refusing it at read time hid every ordinary file below a
/// non-UTF-8 name). That one is the accepted window; the reindex cell is
/// `a_non_utf8_path_row_is_withheld_and_removed_without_copying_its_text`.
const LOSSY: &[(&str, &str)] = &[
    (
        "backfill_stored",
        "stored text of a lossy path: judged by the reindex (R3-6 window)",
    ),
    ("requirements", "Fx::rel is lossy for a non-UTF-8 name"),
    (
        "external_authority",
        "Fx::rel is lossy for a non-UTF-8 name",
    ),
];

/// Whether the temp directory's filesystem accepts a name that is not valid UTF-8. APFS does not:
/// `mkdir` and `symlink` fail `EILSEQ` ("Illegal byte sequence"), so a test that must create such
/// a name has nothing to observe on macOS (CI run 41344511357, macos-latest). The layout and the
/// tests that need one are left out there and say so, instead of passing without creating it.
pub(super) const FS_KEEPS_NON_UTF8_NAMES: bool = cfg!(not(target_os = "macos"));

pub(super) fn layouts() -> Vec<Layout> {
    let mut all = vec![
        Layout {
            name: "R1 plain file in the project",
            verdict: Verdict::Admit,
            comparable: true,
            why_not_comparable: "",
            skip: &[],
            build: |b| {
                let p = project(b);
                target(&p.join("docs"));
                fx(&p, &p.join("docs"), None)
            },
        },
        Layout {
            name: "R2 leaf link, absolute target outside the repository",
            verdict: Verdict::Refuse,
            comparable: true,
            why_not_comparable: "",
            skip: &[],
            build: |b| {
                let p = project(b);
                let out = b.join("out");
                target(&out);
                ln(out.join("x.md"), &p.join("docs/x.md"));
                fx(&p, &p.join("docs"), None)
            },
        },
        Layout {
            name: "R3 leaf link, relative target outside the repository",
            verdict: Verdict::Refuse,
            comparable: true,
            why_not_comparable: "",
            skip: &[],
            build: |b| {
                let p = project(b);
                target(&b.join("out"));
                ln("../../out/x.md", &p.join("docs/x.md"));
                fx(&p, &p.join("docs"), None)
            },
        },
        Layout {
            name: "R4 directory link out of the repository (force_include reaches it)",
            verdict: Verdict::Refuse,
            comparable: true,
            why_not_comparable: "",
            skip: &[],
            build: |b| {
                let p = project(b);
                let out = b.join("out");
                target(&out);
                ln(&out, &p.join("docs"));
                fx(&p, &p.join("docs"), Some("docs/**"))
            },
        },
        Layout {
            name: "R5 leaf link to a file inside the repository",
            verdict: Verdict::Admit,
            comparable: true,
            why_not_comparable: "",
            skip: &[WALK_DUP, LINK_SPELLING],
            build: |b| {
                let p = project(b);
                target(&p.join("real"));
                ln("../real/x.md", &p.join("docs/x.md"));
                fx(&p, &p.join("docs"), None)
            },
        },
        Layout {
            name: "R6 directory link that stays inside the repository",
            verdict: Verdict::Admit,
            comparable: true,
            why_not_comparable: "",
            skip: &[LINK_SPELLING],
            build: |b| {
                let p = project(b);
                target(&p.join("real"));
                ln(p.join("real"), &p.join("docs"));
                fx(&p, &p.join("docs"), Some("docs/**"))
            },
        },
        Layout {
            name: "R7 monorepo: leaf link out of the project, inside its git root",
            verdict: Verdict::Admit,
            comparable: true,
            why_not_comparable: "",
            skip: &[LINK_SPELLING],
            build: |b| {
                let g = b.join("g");
                git(&g);
                let p = g.join("pkg");
                target(&g.join("shared"));
                ln("../../shared/x.md", &p.join("docs/x.md"));
                Fx {
                    project: Some((p.clone(), g.clone())),
                    walk_root: p.clone(),
                    md: p.join("docs/x.md"),
                    force_include: None,
                }
            },
        },
        Layout {
            name: "R8 nested repository whose directory link points into its superproject (F2)",
            verdict: Verdict::Refuse,
            comparable: true,
            why_not_comparable: "",
            skip: &[],
            build: |b| {
                let p = project(b);
                let n = p.join("nested");
                git(&n);
                target(&p.join("other"));
                ln(p.join("other"), &n.join("docs"));
                fx(&p, &n.join("docs"), Some("nested/docs/**"))
            },
        },
        Layout {
            name: "R9 dangling leaf link",
            verdict: Verdict::NoBytes,
            comparable: false,
            why_not_comparable: "a dangling link has no target to contain; there are no bytes",
            skip: &[],
            build: |b| {
                let p = project(b);
                let out = b.join("out");
                std::fs::create_dir_all(&out).unwrap();
                ln(out.join("x.md"), &p.join("docs/x.md"));
                fx(&p, &p.join("docs"), None)
            },
        },
        Layout {
            name: "R12 no managed root, no repository: leaf link out",
            verdict: Verdict::Refuse,
            comparable: false,
            why_not_comparable: "with no root to name, the write door applies only its leaf rule; \
                 the read door reads only a spelling that crosses no link",
            skip: NO_PROJECT,
            build: |b| {
                let p = b.join("p");
                let out = b.join("out");
                target(&out);
                ln(out.join("x.md"), &p.join("docs/x.md"));
                Fx {
                    project: None,
                    walk_root: p.clone(),
                    md: p.join("docs/x.md"),
                    force_include: None,
                }
            },
        },
        Layout {
            name: "R13 no managed root, no repository: plain file",
            verdict: Verdict::Admit,
            comparable: true,
            why_not_comparable: "",
            skip: NO_PROJECT,
            build: |b| {
                let p = b.join("p");
                target(&p.join("docs"));
                Fx {
                    project: None,
                    walk_root: p.clone(),
                    md: p.join("docs/x.md"),
                    force_include: None,
                }
            },
        },
        Layout {
            name: "R15 non-UTF-8 directory name, leaf links out (review round 2, V10)",
            verdict: Verdict::Refuse,
            comparable: true,
            why_not_comparable: "",
            skip: LOSSY,
            build: |b| {
                use std::os::unix::ffi::OsStrExt;
                let p = project(b);
                let d = p.join(std::ffi::OsStr::from_bytes(b"d\xff"));
                let out = b.join("out");
                target(&out);
                ln(out.join("x.md"), &d.join("x.md"));
                fx(&p, &d, None)
            },
        },
        Layout {
            name: "R14 no managed root, no repository: directory link out",
            verdict: Verdict::Refuse,
            comparable: false,
            why_not_comparable: "with no root to name, the write door cannot judge a parent link; \
                 the read door reads only a spelling that crosses no link",
            skip: NO_PROJECT,
            build: |b| {
                let p = b.join("p");
                let out = b.join("out");
                target(&out);
                ln(&out, &p.join("docs"));
                Fx {
                    project: None,
                    walk_root: p.clone(),
                    md: p.join("docs/x.md"),
                    force_include: Some("docs/**"),
                }
            },
        },
    ];
    if !FS_KEEPS_NON_UTF8_NAMES {
        all.retain(|l| !l.name.starts_with("R15 "));
    }
    all
}

// ---------------------------------------------------------------------------------------------
// The sites.
// ---------------------------------------------------------------------------------------------

struct Cap {
    seen: Arc<parking_lot::Mutex<Vec<String>>>,
    dims: usize,
}

#[async_trait::async_trait]
impl codescout_embed::Embedder for Cap {
    fn dimensions(&self) -> usize {
        self.dims
    }
    async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
        let mut g = self.seen.lock();
        for t in texts {
            g.push(t.to_string());
        }
        Ok(texts.iter().map(|_| vec![0.5; self.dims]).collect())
    }
}

fn svc(
    dims: usize,
) -> (
    Arc<crate::librarian::embedding::EmbeddingService>,
    Arc<parking_lot::Mutex<Vec<String>>>,
) {
    let seen = Arc::new(parking_lot::Mutex::new(Vec::new()));
    (
        Arc::new(crate::librarian::embedding::EmbeddingService::new(
            Arc::new(Cap {
                seen: seen.clone(),
                dims,
            }),
        )),
        seen,
    )
}

fn rules() -> Vec<crate::librarian::classify::CompiledRule> {
    crate::librarian::classify::load_rules("[[rule]]\nglob = \"**/*.md\"\nkind = \"doc\"\n")
        .unwrap()
}

fn ctx_for(
    fx: &Fx,
    embedding: Option<Arc<crate::librarian::embedding::EmbeddingService>>,
) -> (ToolContext, Arc<InMemoryArtifactStore>) {
    let store = Arc::new(InMemoryArtifactStore::default());
    let mut b = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_rules(rules())
        .with_artifact_store(store.clone());
    if let Some((p, g)) = &fx.project {
        b = b.with_current_project(Arc::new(
            crate::librarian::current_project::CurrentProject {
                abs_path: p.clone(),
                git_root: g.clone(),
                main_root: None,
                umbrella: None,
            },
        ));
    }
    if let Some(e) = embedding {
        b = b.with_embedding(e);
    }
    // The layout's project becomes a real opted-in checkout (its empty `.git` marker directory
    // makes way for one) that keeps its old rows, so a reindex fills the old catalog and a read
    // site reads the checkout.
    if let Some((_, g)) = &fx.project {
        let _ = std::fs::remove_dir(g.join(".git"));
        b = b.with_kept_checkouts();
    }
    (b.build(), store)
}

/// Seed a catalog row for `path` WITHOUT reading it: the state an older catalog, or a file
/// replaced by a link after indexing, leaves behind.
fn seed(ctx: &ToolContext, path: &Path, title: Option<&str>) -> String {
    let id = crate::librarian::ids::artifact_id_from_abs(path);
    let mut b = crate::librarian::preview::row::TestArtifactRowBuilder::new(&id)
        .with_abs_path(path)
        .with_kind("doc")
        .with_status("draft");
    if let Some(t) = title {
        b = b.with_title(t);
    }
    artifact::upsert(&ctx.catalog.lock(), &b.build()).unwrap();
    id
}

fn aug_row(id: &str, params: serde_json::Value) -> augmentation::AugmentationRow {
    augmentation::AugmentationRow {
        artifact_id: id.to_string(),
        prompt: "p".to_string(),
        params: params.to_string(),
        created_at: "2026-01-01T00:00:00.000Z".to_string(),
        updated_at: "2026-01-01T00:00:00.000Z".to_string(),
        params_schema: None,
        append_mode: false,
        history_cap: None,
        entry_collection: None,
    }
}

/// A regular control document in the project, to carry an augmentation.
fn control_row(ctx: &ToolContext, fx: &Fx, params: serde_json::Value) -> String {
    let c = fx.base_dir().join("control.md");
    std::fs::write(&c, "# control\n").unwrap();
    let id = seed(ctx, &c, Some("control"));
    augmentation::upsert(&ctx.catalog.lock(), &aug_row(&id, params)).unwrap();
    id
}

fn seed_chunks(ctx: &ToolContext, id: &str) -> Vec<crate::librarian::indexer::EmbedQueueItem> {
    crate::librarian::indexer::embed_queue_items(
        &ctx.catalog.lock(),
        id,
        None,
        &doc_text(),
        crate::librarian::catalog::chunk::ChunkGrain::Chunk,
    )
    .unwrap()
}

fn has(v: &impl std::fmt::Display) -> bool {
    v.to_string().contains(MARK)
}

fn out<T: std::fmt::Display, E: std::fmt::Display>(r: Result<T, E>) -> bool {
    match r {
        Ok(v) => has(&v),
        Err(e) => has(&format!("{e:#}")),
    }
}

fn out_anyhow<T: std::fmt::Display>(r: anyhow::Result<T>) -> bool {
    match r {
        Ok(v) => has(&v),
        Err(e) => has(&format!("{e:#}")),
    }
}

pub(super) type SiteFn =
    for<'a> fn(&'a Fx) -> std::pin::Pin<Box<dyn std::future::Future<Output = bool> + 'a>>;

/// `(name, row of the Phase 1 path table it drives, adapter)`.
pub(super) fn read_sites() -> Vec<(&'static str, &'static str, SiteFn)> {
    vec![
        ("walk", "#1 indexer walk", |fx| Box::pin(site_walk(fx))),
        ("backfill_disk", "#3 backfill, no stored chunks", |fx| {
            Box::pin(site_backfill_disk(fx))
        }),
        ("backfill_stored", "#4 backfill, stored chunks", |fx| {
            Box::pin(site_backfill_stored(fx))
        }),
        ("doctor", "#18 doctor scans", |fx| Box::pin(site_doctor(fx))),
        ("link_scan", "#19 link_scan", |fx| {
            Box::pin(site_link_scan(fx))
        }),
        ("requirements", "#20 requirements tag_values_from", |fx| {
            Box::pin(site_requirements(fx))
        }),
        (
            "external_authority",
            "#21 doctor external_prefix authority",
            |fx| Box::pin(site_external_authority(fx)),
        ),
    ]
}

async fn site_walk(fx: &Fx) -> bool {
    if let Some(pat) = fx.force_include {
        let cfg = fx.walk_root.join(".codescout");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(
            cfg.join("project.toml"),
            format!("[ignored_paths]\nforce_include = [\"{pat}\"]\n"),
        )
        .unwrap();
    }
    let (ctx, _) = ctx_for(fx, None);
    let id = crate::librarian::ids::artifact_id_from_abs(&fx.md);
    let (_, queue) = crate::librarian::indexer::index_repo_sync(
        &ctx.catalog.lock(),
        &rules(),
        &fx.walk_root,
        &globset::GlobSet::empty(),
        true,
        false,
        false,
    )
    .unwrap();
    let queued = queue
        .iter()
        .any(|q| q.artifact_id == id && q.text.contains(MARK));
    let stored: i64 = ctx
        .catalog
        .lock()
        .conn
        .query_row(
            "SELECT COUNT(*) FROM artifact_chunk WHERE artifact_id = ?1 AND instr(content, ?2) > 0",
            rusqlite::params![id, MARK],
            |r| r.get(0),
        )
        .unwrap();
    queued || stored > 0
}

async fn site_backfill_disk(fx: &Fx) -> bool {
    let (ctx, _) = ctx_for(fx, None);
    seed(&ctx, &fx.md, None);
    let (e, seen) = svc(4);
    let store = InMemoryArtifactStore::default();
    let _ = crate::librarian::indexer::backfill_chunk_vectors(
        &ctx.catalog,
        &e,
        10,
        None,
        crate::librarian::indexer::BackfillTarget::Store {
            store: &store,
            project_id: "p",
        },
        &[],
    )
    .await;
    let embedded = seen.lock().iter().any(|t| t.contains(MARK));
    embedded
}

async fn site_backfill_stored(fx: &Fx) -> bool {
    let (ctx, _) = ctx_for(fx, None);
    let id = seed(&ctx, &fx.md, None);
    seed_chunks(&ctx, &id);
    let (e, seen) = svc(768);
    let _ = crate::librarian::indexer::backfill_chunk_vectors(
        &ctx.catalog,
        &e,
        10,
        None,
        crate::librarian::indexer::BackfillTarget::SqliteVec,
        &[],
    )
    .await;
    let embedded = seen.lock().iter().any(|t| t.contains(MARK));
    embedded
}

async fn site_doctor(fx: &Fx) -> bool {
    // `doctor` reads a checkout's derived index and refuses a context with no checkout: the
    // layout's project becomes a real opted-in repository (its empty `.git` marker directory
    // makes way for one), in an umbrella that keeps its old rows, so the row scans run.
    let (p, g) = fx
        .project
        .clone()
        .expect("a layout with no project skips the doctor site");
    let _ = std::fs::remove_dir_all(g.join(".git"));
    super::testfixture::opt_in_in_place(&g);
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_rules(rules())
        .with_current_project(Arc::new(
            crate::librarian::current_project::CurrentProject {
                abs_path: p,
                git_root: g.clone(),
                main_root: None,
                umbrella: None,
            },
        ))
        .with_umbrellas(super::testfixture::rows_kept_umbrella(&g))
        .build();
    seed(&ctx, &fx.md, None);
    // A terminal bug row, so `terminal_status_with_caveat` (a scan that reads through the scope's
    // door, `DoctorScope::read_text`) echoes the target's `unverified:` caveat; the frontmatter
    // `id:` is echoed by `check_frontmatter_id_matches_catalog` (a door passed in). Both must stay
    // silent for a refused layout.
    let id = crate::librarian::ids::artifact_id_from_abs(&fx.md);
    ctx.catalog
        .lock()
        .conn
        .execute(
            "UPDATE artifact SET kind = 'bug', status = 'fixed' WHERE id = ?1",
            rusqlite::params![id],
        )
        .unwrap();
    out_anyhow(doctor::call(&ctx, json!({})).await)
}

async fn site_link_scan(fx: &Fx) -> bool {
    // `link_scan` reads a checkout's derived index and refuses a context with no checkout: the
    // layout's project becomes a real opted-in repository (its empty `.git` marker directory makes
    // way for one), as for the doctor site. The probe's `<stem>:TOKEN` is a legacy form of the
    // report, found in the file through the read door. The index lists every readable file of the
    // repository, so the marker came out of THIS layout's file only when the report names that
    // file: the marker of another file (the target of a link) is not this site's.
    let (p, g) = fx
        .project
        .clone()
        .expect("a layout with no project skips the link_scan site");
    let rel = fx
        .md
        .strip_prefix(&g)
        .map(|r| r.to_string_lossy().replace('\\', "/"))
        .expect("the layout's file is under its git root");
    let _ = std::fs::remove_dir_all(g.join(".git"));
    super::testfixture::opt_in_in_place(&g);
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_rules(rules())
        .with_current_project(Arc::new(
            crate::librarian::current_project::CurrentProject {
                abs_path: p,
                git_root: g,
                main_root: None,
                umbrella: None,
            },
        ))
        .build();
    match link_scan::call(&ctx, json!({})).await {
        Ok(out) => out["legacy_forms"]["items"]
            .as_array()
            .is_some_and(|items| {
                items.iter().any(|i| {
                    i["rel_path"] == rel && i["raw"].as_str().is_some_and(|r| r.contains(MARK))
                })
            }),
        Err(_) => false,
    }
}

async fn site_requirements(fx: &Fx) -> bool {
    let base = fx.base_dir();
    let cfg = base.join(".codescout");
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::write(
        cfg.join("requirements.toml"),
        format!(
            "[[require]]\nkind = \"bug\"\ntag_prefix = \"cluster/\"\ntag_values_from = [\"{}\"]\n\
             tag_declared_by = \"- \"\n",
            fx.rel(&fx.md)
        ),
    )
    .unwrap();
    out(crate::librarian::requirements::enforce_on_create(
        &base,
        "bug",
        &["cluster/nope".to_string()],
        "body",
    )
    .map(|_| ""))
}

async fn site_external_authority(fx: &Fx) -> bool {
    let base = fx.base_dir();
    let declaring = base.join("declaring.md");
    std::fs::write(&declaring, "# d\n").unwrap();
    // The site's output is a yes/no ("holds a `TC-<n>` id"), so "the bytes came out" here means
    // "the target was read": `None` is only possible after reading `TC-1` from it. The authority
    // is relative to the declaring file's git root (else its directory), as the site reads it.
    let anchor = fx
        .project
        .as_ref()
        .map(|(_, g)| g.clone())
        .unwrap_or_else(|| base.clone());
    let authority = fx
        .md
        .strip_prefix(&anchor)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let door = crate::librarian::read_door::ReadDoor::new(fx.roots());
    doctor::external_authority_problem(&door, "TC", &declaring, &authority).is_none()
}

fn write_containment_admits(fx: &Fx) -> bool {
    crate::librarian::util::refuse_catalogued_path_outside_repo(&fx.roots(), &fx.md, "write")
        .is_ok()
}

fn write_door_admits(fx: &Fx) -> bool {
    crate::librarian::util::refuse_write_through_symlink(&fx.md).is_ok()
        && write_containment_admits(fx)
}

/// Run one site over one freshly built layout (every site gets its own tempdir, so no site sees
/// another site's catalog or config).
pub(super) async fn run_site(layout: &Layout, site: SiteFn) -> bool {
    let tmp = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(tmp.path()).unwrap();
    let fx = (layout.build)(&base);
    site(&fx).await
}

#[tokio::test]
async fn read_door_site_table() {
    let mut failures: Vec<String> = Vec::new();
    let mut table: Vec<String> = Vec::new();
    for layout in layouts() {
        let mut cells: Vec<String> = Vec::new();
        for (site, row, f) in read_sites() {
            if let Some((_, why)) = layout.skip.iter().find(|(s, _)| *s == site) {
                cells.push(format!("{site}=n/a({why})"));
                continue;
            }
            let seen = run_site(&layout, f).await;
            let want = layout.verdict == Verdict::Admit;
            cells.push(format!("{site}={}", if seen { "OUT" } else { "-" }));
            if seen != want {
                failures.push(format!(
                    "{} / {site} ({row}): marker {} but the verdict is {:?}",
                    layout.name,
                    if seen { "CAME OUT" } else { "did not come out" },
                    layout.verdict
                ));
            }
        }
        // The write door answers for the full-write and containment columns of the table.
        let tmp = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(tmp.path()).unwrap();
        let fx = (layout.build)(&base);
        let write_full = write_door_admits(&fx);
        let write_contained = write_containment_admits(&fx);
        if layout.comparable && write_contained != (layout.verdict == Verdict::Admit) {
            failures.push(format!(
                "{}: the write door's containment answer ({}) disagrees with the read verdict {:?}",
                layout.name,
                if write_contained { "admit" } else { "refuse" },
                layout.verdict
            ));
        }
        if !layout.comparable {
            assert!(
                !layout.why_not_comparable.is_empty(),
                "{}: a non-comparable row must say why",
                layout.name
            );
        }
        table.push(format!(
            "{:?} {} [write door: containment {}, full {}] {}",
            layout.verdict,
            layout.name,
            write_contained,
            write_full,
            cells.join(" ")
        ));
    }
    for line in &table {
        println!("TABLE {line}");
    }
    assert!(
        failures.is_empty(),
        "{} cell(s) break the read invariant:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

// ---------------------------------------------------------------------------------------------
// The deny-list layer: a target INSIDE the judged root that the read deny-list names.
// ---------------------------------------------------------------------------------------------

/// The deny-list rows. `$HOME` decides the deny list and a test must not mutate the process
/// environment, so this re-executes its own binary with `HOME` set for the child only. The child
/// builds the layout INSIDE that fake home (a repository whose `.ssh/` holds the target, the
/// active project being the home itself), so containment ADMITS and only the deny layer can
/// refuse. It exits non-zero on any failed assertion.
#[test]
fn deny_listed_target_inside_a_managed_root_reaches_no_read_site() {
    let fake = tempfile::tempdir().unwrap();
    let home = std::fs::canonicalize(fake.path()).unwrap().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "librarian::tools::read_door_tests::read_door_deny_child",
            "--ignored",
            "--nocapture",
        ])
        .env("HOME", &home)
        .env("CS_READ_DOOR_HOME", &home)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("DENY-CHILD-RAN"),
        "the deny-list child failed:\n{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[tokio::test]
#[ignore = "child of deny_listed_target_inside_a_managed_root_reaches_no_read_site"]
async fn read_door_deny_child() {
    let home = PathBuf::from(std::env::var("CS_READ_DOOR_HOME").expect("run by the parent test"));
    assert_eq!(
        std::env::var("HOME").ok().map(PathBuf::from),
        Some(home.clone()),
        "refusing to run unless HOME is the throwaway directory the parent created"
    );
    git(&home);
    target(&home.join(".ssh"));
    std::fs::create_dir_all(home.join(".docker")).unwrap();
    std::fs::write(
        home.join(".docker/config.json"),
        format!("{{\"auths\": {{\"x\": {{\"auth\": \"{MARK}\"}}}}}}"),
    )
    .unwrap();
    let fx = Fx {
        project: Some((home.clone(), home.clone())),
        walk_root: home.clone(),
        md: home.join(".ssh/x.md"),
        force_include: Some(".ssh/**"),
    };
    assert!(
        write_containment_admits(&fx),
        "precondition: containment admits the target, so only the deny layer can refuse it"
    );
    let mut failures = Vec::new();
    for (site, row, f) in read_sites() {
        if f(&fx).await {
            failures.push(format!(
                "{site} ({row}) returned a deny-listed file's bytes"
            ));
        }
    }
    // `params_path` (#16): an agent-named path gets the deny list only (decision D5).
    let (ctx, _) = ctx_for(&fx, None);
    let id = control_row(&ctx, &fx, json!({}));
    let r = super::augment::call(
        &ctx,
        json!({"id": id, "prompt": "p",
               "params_path": home.join(".docker/config.json").to_string_lossy()}),
    )
    .await;
    if r.is_ok() {
        failures.push("params_path (#16) read a deny-listed file".to_string());
    }
    // `doc(get)` on an opted-in checkout (a dotfiles-style repository inside the deny-listed
    // `~/.ssh`): the commit scan indexes the clean committed file, and the body read through the
    // door is refused. The refusal is `body_error`, the preview is null, and every field a walk
    // takes from the file is withheld.
    failures.extend(derived_reads_refuse_a_deny_listed_checkout_file(&home).await);
    println!("DENY-CHILD-RAN");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// ---------------------------------------------------------------------------------------------
// Repository configuration files (#25): fixed names under the project root.
// ---------------------------------------------------------------------------------------------

/// `doc(get)`, `doc(find)` and `librarian(context)` of a clean committed document of an opted-in
/// checkout rooted below the fake `home`'s `.ssh` (so its file is on the read deny-list): what the
/// calls show, as failures. `get` answers `Ok` with `body_error` set, a null preview, a null for
/// each of `ROW_FIELDS_FROM_FILE`; `find` drops the document and counts the drop; none of them
/// shows any of the file's text.
async fn derived_reads_refuse_a_deny_listed_checkout_file(home: &Path) -> Vec<String> {
    use crate::librarian::derived::guard::IGNORE_LINE;
    use crate::librarian::derived::testkit::committed_checkout;
    use crate::librarian::tools::testfixture::{derived_ctx, plain};

    let dots = home.join(".ssh/dots");
    let ignore = format!("{IGNORE_LINE}\n");
    let secret = format!(
        "---\nkind: spec\nstatus: active\ntitle: {MARK} title\n---\n# {MARK} heading\n\nbody\n"
    );
    committed_checkout(&dots, &[(".gitignore", &ignore), ("secret.md", &secret)]);
    let ctx = derived_ctx(plain(&dots), &[]);
    let mut failures = Vec::new();
    let got = match get::call(&ctx, json!({"id": "secret"})).await {
        Ok(got) => got,
        Err(e) => {
            return vec![format!(
                "get of a deny-listed checkout file was refused whole: {e:#}"
            )];
        }
    };
    if !got["body_error"]
        .as_str()
        .is_some_and(|e| e.contains("read deny-list"))
    {
        failures.push(format!("get: no deny-list body_error: {got}"));
    }
    if !got["preview"].is_null() {
        failures.push(format!("get: a preview of a refused file: {got}"));
    }
    for key in crate::librarian::read_door::ROW_FIELDS_FROM_FILE {
        if !got[*key].is_null() {
            failures.push(format!(
                "get: `{key}` of a refused file is not withheld: {got}"
            ));
        }
    }
    if has(&got) {
        failures.push(format!("get: the file's text came out: {got}"));
    }
    // `doc(find)` and `librarian(context)` of the same checkout read the file through the same
    // door: a listing drops the refused document and counts the drop, and no surface prints its
    // text.
    match find::call(&ctx, json!({})).await {
        Ok(listed) => {
            if has(&listed) {
                failures.push(format!("find: the file's text came out: {listed}"));
            }
            if listed["hints"]["dropped_after_page"] != json!(1) {
                failures.push(format!(
                    "find: the dropped document is not counted: {listed}"
                ));
            }
        }
        Err(e) => failures.push(format!(
            "find of a deny-listed checkout file was refused whole: {e:#}"
        )),
    }
    for (name, args) in [
        ("context topic", json!({"topic": MARK})),
        ("context anchor", json!({"anchor_id": "secret"})),
    ] {
        let shown = match context::call(&ctx, args).await {
            Ok(c) => c.to_string(),
            Err(e) => format!("{e:#}"),
        };
        if has(&shown) {
            failures.push(format!("{name}: the file's text came out: {shown}"));
        }
    }
    failures
}

/// Each loader of a repository config file, over three spellings of the file: a plain file, an
/// in-repo link (ADMIT: the bytes are the repository's own) and a link out of the repository
/// (REFUSE). Each loader's observation is whether the config's content TOOK EFFECT.
#[test]
fn repository_config_files_are_read_only_through_the_door() {
    type Loader = fn(&Path) -> bool;
    let wanted_backend = if cfg!(feature = "server-stack") {
        "sqlite-vec"
    } else {
        "qdrant"
    };
    let backend_toml = format!("[librarian]\nvector_backend = \"{wanted_backend}\"\n");
    let loaders: Vec<(&str, String, Loader)> = vec![
        (
            ".codescout/librarian.toml",
            "[[rule]]\nglob = \"**/*.md\"\nkind = \"fromconfig\"\n".to_string(),
            |p| {
                crate::librarian::classify::load_project_rules(p)
                    .map(|r| !r.is_empty())
                    .unwrap_or(false)
            },
        ),
        (
            ".codescout/project.toml",
            "[librarian]\nchunk_grain = false\n".to_string(),
            |p| {
                crate::librarian::catalog::chunk::ChunkGrain::resolve(p.to_str())
                    == crate::librarian::catalog::chunk::ChunkGrain::Artifact
            },
        ),
        (".codescout/project.toml", backend_toml, |p| {
            let got =
                crate::librarian::derived_vectors::ArtifactBackend::resolve_with(None, p.to_str());
            let default = crate::librarian::derived_vectors::ArtifactBackend::resolve_with(
                None,
                Some("/nonexistent-codescout-probe"),
            );
            got != default
        }),
        (
            ".codescout/project.toml",
            "[ignored_paths]\nforce_include = [\"hidden/**\"]\n".to_string(),
            |p| {
                std::fs::write(p.join(".gitignore"), "hidden/\n").unwrap();
                std::fs::create_dir_all(p.join("hidden")).unwrap();
                std::fs::write(p.join("hidden/y.md"), "# y\n").unwrap();
                let cat = Catalog::open_in_memory().unwrap();
                crate::librarian::indexer::index_repo_sync(
                    &cat,
                    &rules(),
                    p,
                    &globset::GlobSet::empty(),
                    false,
                    false,
                    false,
                )
                .unwrap();
                let id = crate::librarian::ids::artifact_id_from_abs(&p.join("hidden/y.md"));
                artifact::get(&cat, &id).unwrap().is_some()
            },
        ),
        (
            ".codescout/requirements.toml",
            "[[require]]\nkind = \"bug\"\nsections = [\"Zzz configured section\"]\n".to_string(),
            |p| {
                crate::librarian::requirements::enforce_on_create(p, "bug", &[], "body")
                    .err()
                    .is_some_and(|e| format!("{e:#}").contains("Zzz configured section"))
            },
        ),
        (
            ".codescout/key-space.toml",
            "exclude = [\"contrib\"]\n".to_string(),
            |p| {
                crate::librarian::identity::key_space::load(p)
                    .map(|k| k.is_outside("contrib/x.md"))
                    .unwrap_or(false)
            },
        ),
        (
            ".codescout/workspace.toml",
            "[[umbrella]]\nname = \"fromconfig\"\nmembers = []\n".to_string(),
            |p| !crate::librarian::current_project::load_project_umbrellas(p).is_empty(),
        ),
    ];
    let mut failures = Vec::new();
    for (rel, text, load) in &loaders {
        for (shape, want) in [
            ("plain", true),
            ("in-repo link", true),
            ("outward link", false),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let base = std::fs::canonicalize(tmp.path()).unwrap();
            let p = project(&base);
            let cfg = p.join(rel);
            std::fs::create_dir_all(cfg.parent().unwrap()).unwrap();
            match shape {
                "plain" => std::fs::write(&cfg, text).unwrap(),
                "in-repo link" => {
                    std::fs::write(p.join("cfg-real.toml"), text).unwrap();
                    ln(p.join("cfg-real.toml"), &cfg);
                }
                _ => {
                    let out = base.join("out");
                    std::fs::create_dir_all(&out).unwrap();
                    std::fs::write(out.join("cfg.toml"), text).unwrap();
                    ln(out.join("cfg.toml"), &cfg);
                }
            }
            let took_effect = load(&p);
            if took_effect != want {
                failures.push(format!(
                    "{rel} as {shape}: content {} effect",
                    if took_effect { "TOOK" } else { "did not take" }
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// ---------------------------------------------------------------------------------------------
// Rows an older walk catalogued (#2): reclaimed, or kept and cleared (decision D4).
// ---------------------------------------------------------------------------------------------

// ---------------------------------------------------------------------------------------------
// Review round 2.
// ---------------------------------------------------------------------------------------------

// ---------------------------------------------------------------------------------------------
// Review round 3. The premise: a stored row's text is tainted by WHEN it was ingested. A post-fix
// walk reads only through the door, so only a pre-fix row can hold text from outside, and the
// reindex judges every stored row of its root on every run (the walk through the door, the
// reclamation through the door and `stored_path_is_risky`). So the first post-fix reindex of a
// root is the migration: each test below builds the REAL pre-fix state, runs ONE reindex, and
// asserts the surface. Before that reindex is the accepted window (issue, Review round 3).
// ---------------------------------------------------------------------------------------------

/// R3-3: a shadow row of a worktree session is seeded from the main row. After ONE reindex of
/// the main checkout the main row is cleared, so a shadow seeded from it holds nothing of the
/// target.
#[tokio::test]
async fn a_shadow_seeded_from_a_pre_fix_row_after_one_reindex_holds_nothing_of_it() {
    let tmp = tempfile::tempdir().unwrap();
    let b = std::fs::canonicalize(tmp.path()).unwrap();
    let m = project(&b);
    target(&b.join("out"));
    ln(b.join("out/x.md"), &m.join("docs/x.md"));
    let w = m.join(".worktrees/feat");
    std::fs::create_dir_all(w.join("docs")).unwrap();
    std::fs::write(w.join(".git"), "gitdir: ../../.git/worktrees/feat\n").unwrap();
    ln(b.join("out/x.md"), &w.join("docs/x.md"));
    let md = m.join("docs/x.md");
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_rules(rules())
        .with_artifact_store(Arc::new(InMemoryArtifactStore::default()))
        .with_current_project(Arc::new(
            crate::librarian::current_project::CurrentProject {
                abs_path: w.clone(),
                git_root: w.clone(),
                main_root: Some(m.clone()),
                umbrella: None,
            },
        ))
        .build();
    // The pre-fix row: what a pre-fix walk stored from the target, with history so it is kept.
    let id = seed(&ctx, &md, Some(&format!("{MARK} title")));
    ctx.catalog
        .lock()
        .conn
        .execute(
            "UPDATE artifact SET topic = ?2, tags = ?3, owners = ?4, time_scope = ?5 WHERE id = ?1",
            rusqlite::params![
                id,
                format!("{MARK}topic"),
                format!("[\"{MARK}tag\"]"),
                format!("[\"{MARK}owner\"]"),
                format!("{MARK}timescope")
            ],
        )
        .unwrap();
    augmentation::upsert(&ctx.catalog.lock(), &aug_row(&id, json!({"note": "mine"}))).unwrap();
    // ONE post-fix reindex of the main checkout (the worktree session's own reindex skips a
    // linked worktree, so the main root is walked directly).
    crate::librarian::indexer::index_repo_sync(
        &ctx.catalog.lock(),
        &rules(),
        &m,
        &globset::GlobSet::empty(),
        false,
        false,
        false,
    )
    .unwrap();
    // The shadow an earlier worktree session left, seeded from the (now cleared) main row.
    super::worktree::test_support::seed_shadow(&ctx.catalog.lock(), &ctx, &id);
    let cat = ctx.catalog.lock();
    let shadow: Vec<String> = cat
        .conn
        .prepare("SELECT COALESCE(title,'') || COALESCE(topic,'') || tags || owners FROM artifact")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert!(shadow.iter().all(|s| !s.contains(MARK)), "{shadow:?}");
}

// ---------------------------------------------------------------------------------------------
// Review round 4.
// ---------------------------------------------------------------------------------------------

// ---------------------------------------------------------------------------------------------
// Review round 5.
// ---------------------------------------------------------------------------------------------

/// R4-3b, a KNOWN LIMIT kept as an expected failure: the window fork's own event is immutable
/// (events are append-only by contract) and keeps the pre-fix values; deleting the row it hangs on
/// cascades it, and the events delete trigger copies its payload into the audit trail. The
/// operator remedy is in the issue (Review round 4).
#[tokio::test]
#[should_panic(expected = "the window fork's payload reached the trail")]
async fn known_gap_deleting_a_window_forks_row_copies_its_payload_into_the_trail() {
    let (_tmp, ctx, _id, _w, m) = window_fork().await;
    crate::librarian::indexer::index_repo_sync(
        &ctx.catalog.lock(),
        &rules(),
        &m,
        &globset::GlobSet::empty(),
        false,
        false,
        false,
    )
    .unwrap();
    let cat = ctx.catalog.lock();
    let shadow: String = cat
        .conn
        .query_row(
            "SELECT artifact_id FROM events WHERE kind = 'worktree_fork'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    cat.conn
        .execute("DELETE FROM artifact WHERE id = ?1", [&shadow])
        .unwrap();
    let copied: i64 = cat
        .conn
        .query_row(
            "SELECT COUNT(*) FROM catalog_audit WHERE tbl = 'events' AND op = 'delete' \
             AND instr(payload, ?1) > 0",
            [MARK],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(copied, 0, "the window fork's payload reached the trail");
}

/// The pre-fix main row (stored fields from the target, history so it is kept) and a worktree
/// session's write to it IN THE WINDOW, which forks it. Returns the context, the main id, the
/// worktree root and the main root.
async fn window_fork() -> (tempfile::TempDir, ToolContext, String, PathBuf, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let b = std::fs::canonicalize(tmp.path()).unwrap();
    let m = project(&b);
    target(&b.join("out"));
    ln(b.join("out/x.md"), &m.join("docs/x.md"));
    let w = m.join(".worktrees/feat");
    std::fs::create_dir_all(w.join("docs")).unwrap();
    std::fs::write(w.join(".git"), "gitdir: ../../.git/worktrees/feat\n").unwrap();
    ln(b.join("out/x.md"), &w.join("docs/x.md"));
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_rules(rules())
        .with_artifact_store(Arc::new(InMemoryArtifactStore::default()))
        .with_current_project(Arc::new(
            crate::librarian::current_project::CurrentProject {
                abs_path: w.clone(),
                git_root: w.clone(),
                main_root: Some(m.clone()),
                umbrella: None,
            },
        ))
        .build();
    let id = seed(&ctx, &m.join("docs/x.md"), Some(&format!("{MARK} title")));
    ctx.catalog
        .lock()
        .conn
        .execute(
            "UPDATE artifact SET topic = ?2 WHERE id = ?1",
            rusqlite::params![id, format!("{MARK}topic")],
        )
        .unwrap();
    augmentation::upsert(&ctx.catalog.lock(), &aug_row(&id, json!({"note": "mine"}))).unwrap();
    // A fork of the main row, as a worktree session's write recorded it before writers stopped forking.
    {
        let cat = ctx.catalog.lock();
        let main_row = artifact::get(&cat, &id).unwrap().unwrap();
        let shadow = super::worktree::test_support::seed_shadow(&cat, &ctx, &id);
        super::worktree::test_support::seed_fork_event(&cat, &shadow, &main_row);
    }
    (tmp, ctx, id, w, m)
}

/// R5-8: the operator remedy for an existing window-fork event, as the issue states it (run with
/// the MCP server stopped). Deleting the event writes a delete image holding its payload; that
/// image is then rewritten IN PLACE, as `elide_values` does, so the trail keeps every `seq`.
#[tokio::test]
async fn the_window_fork_remedy_rewrites_the_audit_payload_in_place() {
    let (_tmp, ctx, _id, _w, _m) = window_fork().await;
    let cat = ctx.catalog.lock();
    let fork: String = cat
        .conn
        .query_row(
            "SELECT id FROM events WHERE kind = 'worktree_fork'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let rows_before: i64 = cat
        .conn
        .query_row("SELECT COUNT(*) FROM catalog_audit", [], |r| r.get(0))
        .unwrap();
    // The issue's steps 2 and 3, verbatim but for the id.
    cat.conn
        .execute_batch(&format!(
            "DELETE FROM events WHERE id = '{fork}';\n\
             UPDATE catalog_audit SET payload = json_set(payload, '$.payload', \
             json('{{\"elided\":\"read-door\"}}')) WHERE tbl = 'events' AND op = 'delete' \
             AND row_id = '{fork}';"
        ))
        .unwrap();
    let rows_after: i64 = cat
        .conn
        .query_row("SELECT COUNT(*) FROM catalog_audit", [], |r| r.get(0))
        .unwrap();
    let (max_seq, count): (i64, i64) = cat
        .conn
        .query_row("SELECT MAX(seq), COUNT(*) FROM catalog_audit", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(
        rows_after,
        rows_before + 1,
        "the delete image is kept, not removed"
    );
    assert_eq!(max_seq, count, "no seq gap");
    let leaking: i64 = cat
        .conn
        .query_row(
            "SELECT COUNT(*) FROM catalog_audit WHERE tbl = 'events' AND instr(payload, ?1) > 0",
            [MARK],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(leaking, 0, "the fork payload is still in the trail");
}
