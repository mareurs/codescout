//! The read door's layout table: every librarian site that reads the CONTENT of a file a
//! repository or the catalog names, run over one set of layouts, with one verdict per layout.
//!
//! The invariant under test is stated once, in `crate::librarian::read_door`: the librarian hands
//! the bytes of a file that a repository or the catalog names (to a caller) only if the file, AS
//! OPENED, lies inside the root `util::door_root` names for its spelling and is not on the read
//! deny-list; with no root to name, only if its spelling crosses no symbolic link at all.
//!
//! How to read the table. Every layout plants the same marker in a target file (`x.md`) and spells
//! it from a project. Each SITE is an adapter that drives one production read path and answers one
//! question: did the marker come out (to a caller)? A layout's verdict is ADMIT (it must come out
//! of every site), REFUSE (it must come out of none) or NO BYTES (nothing to read). The table
//! asserts:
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
    /// The root the layout is built under.
    root: PathBuf,
    /// The spelled paths of the two targets.
    md: PathBuf,
}

impl Fx {
    fn base_dir(&self) -> PathBuf {
        self.project
            .as_ref()
            .map(|(p, _)| p.clone())
            .unwrap_or_else(|| self.root.clone())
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

fn fx(p: &Path, md_dir: &Path) -> Fx {
    Fx {
        project: Some((p.to_path_buf(), p.to_path_buf())),
        root: p.to_path_buf(),
        md: md_dir.join("x.md"),
    }
}

const LINK_SPELLING: (&str, &str) = (
    "link_scan",
    "the derived index lists a file by its real path, so a link spelling inside the repository is \
     no document of it and the report cannot name it; the target is reported as its own file",
);

/// `doctor` reads each checkout's derived index, which lists a file by its real path (E8-2 T4): a
/// link spelling is no document of it, so what the report shows is the target's own file, judged
/// by where that file lies, not the spelling.
const DOCTOR_REAL_PATH: (&str, &str) = (
    "doctor",
    "the derived index lists a file by its real path, so a link spelling is no document of it; the \
     target is reported (or scoped out) as its own file",
);

/// With no active project `link_scan` and `doctor` refuse the call (E7e-5), so they read nothing.
const NO_PROJECT: &[(&str, &str)] = &[
    ("link_scan", "no active project: link_scan refuses the call"),
    ("doctor", "no active project: doctor refuses the call"),
];

/// Sites that build a relative spelling from the layout (`Fx::rel`), which is lossy for a
/// non-UTF-8 name, so what they would read is not the layout's file.
const LOSSY: &[(&str, &str)] = &[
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
                fx(&p, &p.join("docs"))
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
                fx(&p, &p.join("docs"))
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
                fx(&p, &p.join("docs"))
            },
        },
        Layout {
            name: "R4 directory link out of the repository",
            verdict: Verdict::Refuse,
            comparable: true,
            why_not_comparable: "",
            skip: &[],
            build: |b| {
                let p = project(b);
                let out = b.join("out");
                target(&out);
                ln(&out, &p.join("docs"));
                fx(&p, &p.join("docs"))
            },
        },
        Layout {
            name: "R5 leaf link to a file inside the repository",
            verdict: Verdict::Admit,
            comparable: true,
            why_not_comparable: "",
            skip: &[LINK_SPELLING, DOCTOR_REAL_PATH],
            build: |b| {
                let p = project(b);
                target(&p.join("real"));
                ln("../real/x.md", &p.join("docs/x.md"));
                fx(&p, &p.join("docs"))
            },
        },
        Layout {
            name: "R6 directory link that stays inside the repository",
            verdict: Verdict::Admit,
            comparable: true,
            why_not_comparable: "",
            skip: &[LINK_SPELLING, DOCTOR_REAL_PATH],
            build: |b| {
                let p = project(b);
                target(&p.join("real"));
                ln(p.join("real"), &p.join("docs"));
                fx(&p, &p.join("docs"))
            },
        },
        Layout {
            name: "R7 monorepo: leaf link out of the project, inside its git root",
            verdict: Verdict::Admit,
            comparable: true,
            why_not_comparable: "",
            skip: &[LINK_SPELLING, DOCTOR_REAL_PATH],
            build: |b| {
                let g = b.join("g");
                git(&g);
                let p = g.join("pkg");
                target(&g.join("shared"));
                ln("../../shared/x.md", &p.join("docs/x.md"));
                Fx {
                    project: Some((p.clone(), g.clone())),
                    root: p.clone(),
                    md: p.join("docs/x.md"),
                }
            },
        },
        Layout {
            name: "R8 nested repository whose directory link points into its superproject (F2)",
            verdict: Verdict::Refuse,
            comparable: true,
            why_not_comparable: "",
            skip: &[DOCTOR_REAL_PATH],
            build: |b| {
                let p = project(b);
                let n = p.join("nested");
                git(&n);
                target(&p.join("other"));
                ln(p.join("other"), &n.join("docs"));
                fx(&p, &n.join("docs"))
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
                fx(&p, &p.join("docs"))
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
                    root: p.clone(),
                    md: p.join("docs/x.md"),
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
                    root: p.clone(),
                    md: p.join("docs/x.md"),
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
                fx(&p, &d)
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
                    root: p.clone(),
                    md: p.join("docs/x.md"),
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

fn rules() -> Vec<crate::librarian::classify::CompiledRule> {
    crate::librarian::classify::load_rules("[[rule]]\nglob = \"**/*.md\"\nkind = \"doc\"\n")
        .unwrap()
}

fn ctx_for(fx: &Fx) -> ToolContext {
    let mut b = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).with_rules(rules());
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
    // The layout's project becomes a real opted-in checkout (its empty `.git` marker directory
    // makes way for one) that keeps its old rows, so a read site reads the checkout.
    if let Some((_, g)) = &fx.project {
        let _ = std::fs::remove_dir(g.join(".git"));
        b = b.with_opted_in_checkouts();
    }
    b.build()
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

async fn site_doctor(fx: &Fx) -> bool {
    // `doctor` reads a checkout's derived index and refuses a context with no checkout: the
    // layout's project becomes a real opted-in repository (its empty `.git` marker directory
    // makes way for one).
    let (p, g) = fx
        .project
        .clone()
        .expect("a layout with no project skips the doctor site");
    let _ = std::fs::remove_dir_all(g.join(".git"));
    super::testfixture::opt_in_in_place(&g);
    // The derived index classifies by the committed rules: every markdown file is a fixed bug, so
    // `terminal_status_with_caveat` (a scan that reads through the scope's door,
    // `DoctorScope::read_text`) echoes the target's `unverified:` caveat. It must stay silent for a
    // refused layout.
    std::fs::create_dir_all(g.join(".codescout")).unwrap();
    std::fs::write(
        g.join(".codescout/librarian.toml"),
        "[[rule]]\nglob = \"**/*.md\"\nkind = \"bug\"\nstatus = \"fixed\"\n",
    )
    .unwrap();
    let git = crate::librarian::derived::testkit::git;
    git(&g, &["add", "--", ".codescout/librarian.toml"]);
    git(
        &g,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "rules",
        ],
    );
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
        .build();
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
        root: home.clone(),
        md: home.join(".ssh/x.md"),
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
    let ctx = ctx_for(&fx);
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

/// A committed document of an opted-in checkout whose directory became a link out of the
/// repository: the derived index holds the committed text, the layer over the working tree reads
/// the file through the door and drops the refused document, and no call shows a byte of the
/// link's target. (The layer's own twin is
/// `derived::worktree::tests::a_door_refusal_is_a_skip_that_reads_and_stores_nothing_of_the_outside`.)
// mutation: read the working-tree file in the layer past the door (`std::fs::read`).
#[tokio::test]
async fn a_committed_document_whose_directory_became_a_link_out_of_the_repository_shows_nothing_of_its_target(
) {
    use crate::librarian::derived::guard::IGNORE_LINE;
    use crate::librarian::derived::testkit::committed_checkout;
    use crate::librarian::tools::testfixture::{derived_ctx, plain};

    let tmp = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(tmp.path()).unwrap();
    let repo = base.join("repo");
    let ignore = format!("{IGNORE_LINE}\n");
    committed_checkout(
        &repo,
        &[
            (".gitignore", &ignore),
            (
                "docs/x.md",
                "---\nkind: spec\nstatus: active\ntitle: Committed\n---\n# Committed\n\nbody\n",
            ),
        ],
    );
    let ctx = derived_ctx(plain(&repo), &[]);
    let before = get::call(&ctx, json!({"id": "x"})).await.unwrap();
    assert!(
        !has(&before),
        "precondition: the committed text is not the marker: {before}"
    );

    // The outside file is separate from the repository and carries the marker.
    target(&base.join("out"));
    std::fs::remove_dir_all(repo.join("docs")).unwrap();
    ln(base.join("out"), &repo.join("docs"));
    assert!(
        std::fs::read_to_string(repo.join("docs/x.md"))
            .unwrap()
            .contains(MARK),
        "precondition: the target is reachable through the link"
    );

    let got = get::call(&ctx, json!({"id": "x"})).await;
    assert!(
        got.as_ref().is_err_and(|e| !has(&format!("{e:#}"))),
        "get of a refused file names no text of its target: {got:?}"
    );
    let listed = find::call(&ctx, json!({})).await.unwrap();
    assert!(!has(&listed), "find: the target's text came out: {listed}");
    for args in [json!({"topic": MARK}), json!({"anchor_id": "x"})] {
        let shown = match context::call(&ctx, args).await {
            Ok(c) => c.to_string(),
            Err(e) => format!("{e:#}"),
        };
        assert!(!has(&shown), "context: the target's text came out: {shown}");
    }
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
// The operator remedy for a window-fork event in the audit trail.
// ---------------------------------------------------------------------------------------------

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
/// image is then rewritten IN PLACE, so the trail keeps every `seq`.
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
