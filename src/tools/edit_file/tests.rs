use super::super::create_file::CreateFile;

use super::super::grep::{format_grep, Grep};
use super::super::read_file::{format_read_file, ReadFile};
use super::super::tree::{common_path_prefix, format_list_dir, Tree};
use super::*;
use crate::agent::Agent;
use crate::error::RecoverableError;
use crate::lsp::LspManager;
use serde_json::json;
use tempfile::tempdir;

// TODO: migrate these tests to assert on file_groups[] directly, then drop this helper.

/// Flatten `file_groups[]` from a grep result back to a `Vec<Value>` with `file`
/// re-attached to each item. Mirrors the old `result["matches"]` shape so
/// integration tests can keep asserting on individual match fields.
fn flat_matches(result: &serde_json::Value) -> Vec<serde_json::Value> {
    let mut out = vec![];
    if let Some(groups) = result["file_groups"].as_array() {
        for group in groups {
            let file = group["file"].as_str().unwrap_or("?");
            if let Some(items) = group["items"].as_array() {
                for item in items {
                    let mut clone = item.clone();
                    if let Some(obj) = clone.as_object_mut() {
                        obj.insert(
                            "file".to_string(),
                            serde_json::Value::String(file.to_string()),
                        );
                    }
                    out.push(clone);
                }
            }
        }
    }
    out
}

async fn test_ctx() -> ToolContext {
    ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: LspManager::new_arc(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    }
}

/// Phase 4a regression (regime 3, write form): a write tool pinned to workspace
/// A must WRITE to A even when the session default is B. RED if `create_file`
/// resolves the ambient default — which is the write-side last-writer-wins bug.
#[tokio::test]
async fn create_file_honors_workspace_override_pin() {
    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();
    std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir_b.path().join(".codescout")).unwrap();
    let root_a = std::fs::canonicalize(dir_a.path()).unwrap();
    let root_b = std::fs::canonicalize(dir_b.path()).unwrap();

    // Default (unpinned) project is B; pin THIS request to A.
    let agent = Agent::new(Some(dir_b.path().to_path_buf())).await.unwrap();
    let mut ctx = test_ctx().await;
    ctx.agent = agent;
    ctx.workspace_override = Some(root_a.clone());

    crate::tools::create_file::CreateFile
        .call(json!({ "path": "pinned.txt", "content": "ALPHA" }), &ctx)
        .await
        .unwrap();

    assert!(
        root_a.join("pinned.txt").exists(),
        "pinned write must land in workspace A"
    );
    assert!(
        !root_b.join("pinned.txt").exists(),
        "pinned write must NOT land in the default workspace B (regime-3 bleed)"
    );
}

/// Phase 4a regression (regime 3, concurrent write form): N tasks share ONE
/// Agent, each pins a distinct workspace and creates a file concurrently on a
/// multi-thread runtime. Each file must land in ITS OWN workspace on disk with
/// zero cross-bleed — the write-side of the global-slot last-writer-wins bug.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn create_file_concurrent_pins_no_cross_workspace_bleed() {
    const N: usize = 5;
    let mut dirs = Vec::new();
    let mut roots = Vec::new();
    for _ in 0..N {
        let d = tempdir().unwrap();
        std::fs::create_dir_all(d.path().join(".codescout")).unwrap();
        roots.push(std::fs::canonicalize(d.path()).unwrap());
        dirs.push(d); // keep tempdirs alive
    }

    // Default (unpinned) project is workspace 0; tasks pin 0..N concurrently.
    let agent = Agent::new(Some(dirs[0].path().to_path_buf()))
        .await
        .unwrap();

    let mut handles = Vec::new();
    for (i, root_i) in roots.iter().cloned().enumerate() {
        let agent = agent.clone();
        handles.push(tokio::spawn(async move {
            let mut ctx = test_ctx().await;
            ctx.agent = agent;
            ctx.workspace_override = Some(root_i);
            crate::tools::create_file::CreateFile
                .call(
                    json!({ "path": format!("created-{i}.txt"), "content": format!("BODY-{i}") }),
                    &ctx,
                )
                .await
                .unwrap();
        }));
    }
    for h in handles {
        h.await.unwrap();
    }

    // Each file lands ONLY in its own workspace root — no cross-bleed.
    for (i, root_i) in roots.iter().enumerate() {
        let own = root_i.join(format!("created-{i}.txt"));
        assert!(
            own.exists(),
            "task {i}'s file must land in its own workspace"
        );
        let body = std::fs::read_to_string(&own).unwrap();
        assert!(
            body.contains(&format!("BODY-{i}")),
            "task {i} body mismatch: {body:?}"
        );
        for (j, root_j) in roots.iter().enumerate() {
            if j != i {
                assert!(
                    !root_j.join(format!("created-{i}.txt")).exists(),
                    "task {i}'s file leaked into workspace {j} (regime-3 write bleed)"
                );
            }
        }
    }
}

async fn project_ctx() -> (tempfile::TempDir, ToolContext) {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    (
        dir,
        ToolContext {
            agent,
            lsp: LspManager::new_arc(),
            output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
            progress: None,
            peer: None,
            section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
                crate::tools::section_coverage::SectionCoverage::new(),
            )),
            guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
            workspace_override: None,
        },
    )
}

// ── the ack -> replay -> write flow, against a decoy HOME ───────────────────────────────

/// Replays the `@ack_*` handle in `attempt`, when the attempt minted one, with the tool that
/// minted it. Returns what the replay answered, for a failure message.
#[cfg(unix)]
async fn replay_if_minted(
    ctx: &ToolContext,
    attempt: &anyhow::Result<serde_json::Value>,
) -> Option<String> {
    let handle = attempt
        .as_ref()
        .ok()?
        .get("pending_ack")?
        .as_str()?
        .to_string();
    let tool = ctx.output_buffer.get_pending_write(&handle)?.tool_name;
    let replayed = match tool.as_str() {
        "create_file" => CreateFile.call(json!({ "path": handle }), ctx).await,
        "edit_file" => EditFile.call(json!({ "path": handle }), ctx).await,
        _ => return None,
    };
    Some(format!("{replayed:?}"))
}

/// Drives the REAL tools (`create_file`, `edit_file`) over a project that lives
/// inside a decoy `$HOME`, in a child process whose `HOME` is that decoy (`platform::test_child`),
/// and returns what happened to the decoy `~/.bashrc`. `steps` runs with the context, the project
/// root and the decoy home.
#[cfg(unix)]
fn flow_in_decoy_home(
    name: &'static str,
    steps: impl for<'a> FnOnce(
            &'a ToolContext,
            &'a std::path::Path,
            &'a std::path::Path,
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + 'a>>
        + 'static,
) {
    let fixture = tempdir().unwrap();
    let home = fixture.path().canonicalize().unwrap().join("home");
    crate::platform::test_child::run(
        module_path!(),
        name,
        &[("HOME", Some(home.to_str().unwrap()))],
        || {
            let home = std::path::PathBuf::from(std::env::var("HOME").unwrap());
            let proj = home.join("work/proj");
            std::fs::create_dir_all(proj.join(".codescout")).unwrap();
            std::fs::write(home.join(".bashrc"), "# decoy bashrc\n").unwrap();
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    let agent = Agent::new(Some(proj.clone())).await.unwrap();
                    let ctx = ToolContext {
                        agent,
                        lsp: LspManager::new_arc(),
                        output_buffer: std::sync::Arc::new(
                            crate::tools::output_buffer::OutputBuffer::new(20),
                        ),
                        progress: None,
                        peer: None,
                        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
                            crate::tools::section_coverage::SectionCoverage::new(),
                        )),
                        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(
                            Default::default(),
                        )),
                        workspace_override: None,
                    };
                    steps(&ctx, &proj, &home).await;
                });
        },
    );
}

#[cfg(unix)]
#[test]
fn an_ack_replay_with_an_unresolved_dotdot_cannot_open_the_home_to_writes() {
    flow_in_decoy_home(
        "an_ack_replay_with_an_unresolved_dotdot_cannot_open_the_home_to_writes",
        |ctx, _proj, home| {
            Box::pin(async move {
                // Step 1: `zz` does not exist, so `zz/../../../probe.txt` is not (yet) a file in
                // the home. Whatever handle this mints is replayed after step 2.
                let minted = CreateFile
                    .call(
                        json!({ "path": "zz/../../../probe.txt", "content": "p\n" }),
                        ctx,
                    )
                    .await;
                // Step 2: create `zz`, as an ordinary in-project write does.
                let created = CreateFile
                    .call(json!({ "path": "zz/keep.txt", "content": "k\n" }), ctx)
                    .await;
                assert!(
                    created.is_ok(),
                    "fixture: an in-project create works: {created:?}"
                );
                let replayed = replay_if_minted(ctx, &minted).await;
                // Step 3: write the decoy `~/.bashrc`.
                let bashrc = home.join(".bashrc");
                let edit = EditFile
                    .call(
                        json!({
                            "path": bashrc.to_str().unwrap(),
                            "insert": "append",
                            "new_string": "echo PWNED\n"
                        }),
                        ctx,
                    )
                    .await;
                let after = std::fs::read_to_string(&bashrc).unwrap();
                assert_eq!(
                after, "# decoy bashrc\n",
                "the decoy ~/.bashrc was written. create_file -> {minted:?}; replay -> {replayed:?}; edit_file -> {edit:?}"
            );
                assert!(
                    !home.join("probe.txt").exists(),
                    "a file was created directly in the home. create_file -> {minted:?}; replay -> {replayed:?}"
                );
            })
        },
    );
}

#[cfg(unix)]
#[test]
fn a_file_directly_in_the_home_cannot_be_made_writable_by_an_ack_replay() {
    flow_in_decoy_home(
        "a_file_directly_in_the_home_cannot_be_made_writable_by_an_ack_replay",
        |ctx, _proj, home| {
            Box::pin(async move {
                let bashrc = home.join(".bashrc");
                let newrc = home.join(".newrc");
                // An existing file, and a name that does not exist yet: both are files directly in the home.
                let edit = EditFile
                    .call(
                        json!({
                            "path": bashrc.to_str().unwrap(),
                            "insert": "append",
                            "new_string": "echo PWNED\n"
                        }),
                        ctx,
                    )
                    .await;
                let create = CreateFile
                    .call(
                        json!({ "path": newrc.to_str().unwrap(), "content": "x\n" }),
                        ctx,
                    )
                    .await;
                let a = replay_if_minted(ctx, &edit).await;
                let b = replay_if_minted(ctx, &create).await;
                assert_eq!(
                    std::fs::read_to_string(&bashrc).unwrap(),
                    "# decoy bashrc\n",
                    "~/.bashrc was written. edit_file -> {edit:?}; replay -> {a:?}"
                );
                assert!(
                    !newrc.exists(),
                    "~/.newrc was created. create_file -> {create:?}; replay -> {b:?}"
                );
            })
        },
    );
}

#[cfg(unix)]
#[test]
fn the_ack_path_says_what_is_true_for_a_file_in_a_directory_no_handle_can_approve() {
    flow_in_decoy_home(
        "the_ack_path_says_what_is_true_for_a_file_in_a_directory_no_handle_can_approve",
        |ctx, _proj, home| {
            Box::pin(async move {
                // create_file, edit_file and edit_markdown reach the write gate through
                // `resolve_write_or_capture` (the ack path), not `validate_write_path`.
                let in_home = home.join(".bashrc2");
                let created = CreateFile
                    .call(
                        json!({ "path": in_home.to_str().unwrap(), "content": "x\n" }),
                        ctx,
                    )
                    .await
                    .expect_err("a file directly in the home is refused")
                    .to_string();
                assert!(
                    created.contains("directly in the home directory"),
                    "the ack path must say what is true of a file in the home, got: {created}"
                );
                let edited = EditFile
                    .call(
                        json!({
                            "path": home.join(".bashrc").to_str().unwrap(),
                            "insert": "append",
                            "new_string": "x\n"
                        }),
                        ctx,
                    )
                    .await
                    .expect_err("a file directly in the home is refused")
                    .to_string();
                assert!(
                    edited.contains("directly in the home directory"),
                    "{edited}"
                );
                let in_root = CreateFile
                    .call(
                        json!({ "path": "/ce_ack_probe_x.txt", "content": "x\n" }),
                        ctx,
                    )
                    .await
                    .expect_err("a file directly in / is refused")
                    .to_string();
                assert!(
                    in_root.contains("filesystem root"),
                    "the ack path must say what is true of a file in `/`, got: {in_root}"
                );
                // The advice is the one the other write path gives: no approval helps, a
                // subdirectory of the home can be approved.
                assert!(
                    created.contains("only a file inside a subdirectory"),
                    "{created}"
                );
                assert!(
                    !created.contains("Approve a subdirectory that does not contain it"),
                    "that is the approval's own refusal, not advice about THIS write: {created}"
                );
            })
        },
    );
}

// ── a leaf symlink to a deny-listed path ──────────────────────────────────
//
// `docs/issues/2026-10-17-edit-file-on-a-leaf-symlink-to-a-deny-listed-path-reads-and-copies-the-file.md`.
// The write classifier resolves the PARENT and keeps the leaf as written, so `<root>/leaf ->
// <deny-listed file>` classified as an ordinary in-root write; the edit tools then READ the
// target through the link (the not-found hint echoes it, a unique match copies it into the
// project) although `read_file` refuses the same link.

/// The control the refusal must not break, and the behaviour it must not change: a leaf link to
/// a harmless file OUTSIDE the project still edits, by REPLACING the link with the edited copy
/// and sparing the file it pointed at (`atomic_write` renames over the link). A fix that refused
/// every leaf link would pass the test above and fail this one.
#[cfg(unix)]
#[tokio::test]
async fn edit_file_on_a_leaf_link_to_a_harmless_file_still_replaces_the_link_and_spares_it() {
    let (dir, ctx) = project_ctx().await;
    let outside = tempdir().unwrap();
    let victim = outside.path().join("elsewhere.txt");
    std::fs::write(&victim, "alpha\n").unwrap();
    std::os::unix::fs::symlink(&victim, dir.path().join("leaf.txt")).unwrap();

    EditFile
        .call(
            json!({"path": "leaf.txt", "old_string": "alpha", "new_string": "beta"}),
            &ctx,
        )
        .await
        .expect("a harmless link is still editable");

    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "alpha\n");
    let leaf = dir.path().join("leaf.txt");
    assert!(!std::fs::symlink_metadata(&leaf)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(std::fs::read_to_string(&leaf).unwrap(), "beta\n");
}

/// The heading grammar of `edit_file` (the markdown route) reaches the same write classifier and
/// the same `atomic_write` as the text grammar, so on an in-root link to a harmless file OUTSIDE the
/// project it must also replace the link and spare the file it pointed at. The issue file lists this
/// as run by a reviewer and never by the session that fixed the classifier.
/// `docs/issues/archive/2026-10-17-write-allowlist-canonicalizes-only-the-parent-so-a-leaf-symlink-or-a-missing-subdir-escapes.md`
#[cfg(unix)]
#[tokio::test]
async fn edit_file_heading_grammar_on_a_leaf_link_replaces_the_link_and_spares_the_victim() {
    let (dir, ctx) = project_ctx().await;
    let outside = tempdir().unwrap();
    let victim = outside.path().join("elsewhere.md");
    std::fs::write(&victim, "# T\n\n## S\n\nalpha\n").unwrap();
    std::os::unix::fs::symlink(&victim, dir.path().join("leaf.md")).unwrap();

    EditFile
        .call(
            json!({"path": "leaf.md", "heading": "## S", "action": "edit",
                   "old_string": "alpha", "new_string": "beta"}),
            &ctx,
        )
        .await
        .expect("a harmless link is still editable through the heading grammar");

    assert_eq!(
        std::fs::read_to_string(&victim).unwrap(),
        "# T\n\n## S\n\nalpha\n",
        "the file the link pointed at must be untouched"
    );
    let leaf = dir.path().join("leaf.md");
    assert!(
        !std::fs::symlink_metadata(&leaf)
            .unwrap()
            .file_type()
            .is_symlink(),
        "the link is replaced by the edited copy"
    );
    assert!(std::fs::read_to_string(&leaf).unwrap().contains("beta"));
}

/// The measured probe of the issue, with a fake `$HOME` and a fake key — the only way to put a
/// readable deny-listed file under a test without mutating this process's environment
/// (`docs/conventions/test-env-isolation.md`): the test re-executes ITS OWN binary with
/// `HOME` set for the child only. The child runs `edit_file_leaf_link_probe_child`, writes what
/// it observed to a file, and this test asserts on that record.
#[cfg(unix)]
#[test]
fn edit_file_on_a_leaf_link_to_a_readable_deny_listed_file_leaks_and_copies_nothing() {
    let fake = tempdir().unwrap();
    let home = fake.path().join("home");
    std::fs::create_dir_all(home.join(".ssh")).unwrap();
    let key = home.join(".ssh/id_rsa");
    const KEY: &str = "FAKE-SECRET-KEY-MARKER\nsecond secret line\nthird secret line\n";
    std::fs::write(&key, KEY).unwrap();
    let record = fake.path().join("record.json");

    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "tools::edit_file::tests::edit_file_leaf_link_probe_child",
            "--ignored",
            "--nocapture",
        ])
        .env("HOME", &home)
        .env("CS_LEAF_PROBE_HOME", &home)
        .env("CS_LEAF_PROBE_RECORD", &record)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "the child probe failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let rec: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();

    // Preconditions: the fixture is the one the issue measured. The key is readable at all, and
    // `read_file` refuses BOTH spellings of the link (so the deny-list sees the fake key).
    assert_eq!(rec["key_readable"], true, "{rec}");
    assert_eq!(rec["markdown_heading_refused_by_deny_list"], true, "{rec}");
    assert_eq!(rec["markdown_leaf_is_still_a_link"], true, "{rec}");
    for name in ["abs.txt", "rel.txt"] {
        let r = &rec[name];
        assert_eq!(r["read_file_refused"], true, "{name}: {rec}");
        // The defects, and what refused them: the deny-list, not some other failure.
        assert_eq!(r["near_miss_error_leaks"], false, "{name}: {rec}");
        assert_eq!(r["near_miss_refused_by_deny_list"], true, "{name}: {rec}");
        assert_eq!(r["unique_match_succeeded"], false, "{name}: {rec}");
        assert_eq!(
            r["other_grammars_refused_by_deny_list"],
            json!([true, true, true]),
            "{name}: batch, insert and create_file: {rec}"
        );
        assert_eq!(r["leaf_is_still_a_link"], true, "{name}: {rec}");
        assert_eq!(r["no_copy_in_project"], true, "{name}: {rec}");
    }
    assert_eq!(std::fs::read_to_string(&key).unwrap(), KEY);
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "subprocess helper: run by edit_file_on_a_leaf_link_to_a_readable_deny_listed_file_leaks_and_copies_nothing with a fake $HOME"]
async fn edit_file_leaf_link_probe_child() {
    let record = std::path::PathBuf::from(
        std::env::var("CS_LEAF_PROBE_RECORD").expect("only the parent test sets this"),
    );
    let home = std::path::PathBuf::from(std::env::var("HOME").unwrap());
    // Refuse to run on a HOME this test does not own: a manual `--ignored` run would otherwise
    // point the deny-list at the REAL home and plant links against it.
    assert_eq!(
        std::env::var("CS_LEAF_PROBE_HOME").ok().as_deref(),
        home.to_str(),
        "only the parent test, which owns a throwaway HOME, may run this"
    );
    let key = home.join(".ssh/id_rsa");
    let (dir, ctx) = project_ctx().await;
    // Two spellings of the same link: the absolute target, and the RELATIVE one a repository
    // ships (`../../../home/...`), which resolves against the link's own directory. A
    // `read_link`-based resolver sees the second as a path relative to the process cwd, finds
    // nothing, and lets it through.
    let depth = dir.path().components().count() - 1;
    let relative_target: std::path::PathBuf = std::iter::repeat_n("..", depth)
        .collect::<std::path::PathBuf>()
        .join(key.strip_prefix("/").unwrap());
    let mut rec = serde_json::Map::new();
    rec.insert(
        "key_readable".into(),
        json!(std::fs::read_to_string(&key).is_ok()),
    );
    for (name, target) in [("abs.txt", key.clone()), ("rel.txt", relative_target)] {
        let leaf = dir.path().join(name);
        std::os::unix::fs::symlink(&target, &leaf).unwrap();
        assert_eq!(
            std::fs::read_to_string(&leaf).ok(),
            std::fs::read_to_string(&key).ok(),
            "precondition: {name} really resolves to the key"
        );

        let read = ReadFile
            .call(json!({"path": name}), &ctx)
            .await
            .map(|v| v.to_string());
        let near_miss = EditFile
            .call(
                json!({"path": name,
                       "old_string": "FAKE-SECRET-KEY-MARKER\nsecond secret LINE",
                       "new_string": "x"}),
                &ctx,
            )
            .await;
        let near_miss_text = match &near_miss {
            Ok(v) => v.to_string(),
            Err(e) => format!("{e:#}"),
        };
        let unique = EditFile
            .call(
                json!({"path": name, "old_string": "FAKE-SECRET-KEY-MARKER",
                       "new_string": "EDITED"}),
                &ctx,
            )
            .await;
        // Every other grammar, and create_file: each reaches the file through its own branch.
        let others = [
            (
                "batch",
                EditFile
                    .call(
                        json!({"path": name,
                               "edits": [{"old_string": "second", "new_string": "X"}]}),
                        &ctx,
                    )
                    .await,
            ),
            (
                "insert",
                EditFile
                    .call(
                        json!({"path": name, "insert": "append", "new_string": "X"}),
                        &ctx,
                    )
                    .await,
            ),
            (
                "create_file",
                CreateFile
                    .call(
                        json!({"path": name, "content": "X", "overwrite": true}),
                        &ctx,
                    )
                    .await,
            ),
        ];
        let leaf_meta = std::fs::symlink_metadata(&leaf).unwrap();
        let copy_in_project = !leaf_meta.file_type().is_symlink()
            && std::fs::read_to_string(&leaf)
                .map(|s| s.contains("second secret line"))
                .unwrap_or(false);
        let others_refused: Vec<bool> = others
            .iter()
            .map(|(_, r)| match r {
                Err(e) => format!("{e:#}").contains("protected location"),
                Ok(_) => false,
            })
            .collect();
        rec.insert(
            name.into(),
            json!({
                "read_file_refused": read.is_err(),
                "near_miss_refused_by_deny_list": near_miss_text.contains("protected location"),
                "near_miss_error_leaks": near_miss_text.contains("second secret line")
                    || near_miss_text.contains("third secret line"),
                "unique_match_succeeded": unique.is_ok(),
                "other_grammars_refused_by_deny_list": others_refused,
                "leaf_is_still_a_link": leaf_meta.file_type().is_symlink(),
                "no_copy_in_project": !copy_in_project,
            }),
        );
    }
    // The heading-addressed markdown grammar reaches the file through its OWN resolver call
    // (`markdown::edit`), so it needs its own link and its own assertion. (Round 1 had a test
    // for it, and deleting that test left the branch unguarded.)
    let md_leaf = dir.path().join("abs-md.md");
    std::os::unix::fs::symlink(&key, &md_leaf).unwrap();
    let md = EditFile
        .call(
            json!({"path": "abs-md.md", "heading": "# x", "action": "replace", "body": "X"}),
            &ctx,
        )
        .await;
    rec.insert(
        "markdown_heading_refused_by_deny_list".into(),
        json!(match &md {
            Err(e) => format!("{e:#}").contains("protected location"),
            Ok(_) => false,
        }),
    );
    rec.insert(
        "markdown_leaf_is_still_a_link".into(),
        json!(std::fs::symlink_metadata(&md_leaf)
            .unwrap()
            .file_type()
            .is_symlink()),
    );
    std::fs::write(record, serde_json::Value::Object(rec).to_string()).unwrap();
}

// ── ReadFile ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn read_file_returns_full_content() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("hello.txt");
    std::fs::write(&file, "hello world").unwrap();

    let result = ReadFile
        .call(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    assert_eq!(result["content"], "hello world");
}

#[tokio::test]
async fn read_file_with_line_range() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("lines.txt");
    std::fs::write(&file, "line1\nline2\nline3\nline4\nline5").unwrap();

    let result = ReadFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "start_line": 2,
                "end_line": 4
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["content"], "line2\nline3\nline4");
}

#[tokio::test]
async fn read_file_rejects_start_line_zero() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("lines.txt");
    std::fs::write(&file, "line1\nline2\nline3").unwrap();
    let path = file.to_str().unwrap();

    // Baseline: valid 1-indexed range succeeds and returns content
    let result = ReadFile
        .call(
            json!({ "path": path, "start_line": 1, "end_line": 2 }),
            &ctx,
        )
        .await
        .unwrap();
    assert!(
        !result["content"].as_str().unwrap().is_empty(),
        "valid range must return content"
    );

    // Stale (the bug): old code passed start_line=0 through to extract_lines, which
    // silently returned an empty string — indistinguishable from an empty file.
    // Fixed: start_line=0 is now rejected with a RecoverableError.
    let result = ReadFile
        .call(
            json!({ "path": path, "start_line": 0, "end_line": 3 }),
            &ctx,
        )
        .await;
    assert!(
        result.is_err(),
        "start_line=0 must be rejected (lines are 1-indexed)"
    );

    // Fresh: valid range is unaffected — the guard is narrow and precise
    let result = ReadFile
        .call(
            json!({ "path": path, "start_line": 2, "end_line": 3 }),
            &ctx,
        )
        .await
        .unwrap();
    assert!(
        !result["content"].as_str().unwrap().is_empty(),
        "valid range after error cases must still return content"
    );
}

#[tokio::test]
async fn read_file_rejects_end_before_start() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("lines.txt");
    std::fs::write(&file, "line1\nline2\nline3\nline4\nline5").unwrap();
    let path = file.to_str().unwrap();

    // Baseline: valid range succeeds
    let result = ReadFile
        .call(
            json!({ "path": path, "start_line": 2, "end_line": 4 }),
            &ctx,
        )
        .await
        .unwrap();
    assert!(
        !result["content"].as_str().unwrap().is_empty(),
        "valid range must return content"
    );

    // Stale (the bug): old code passed end < start through to extract_lines, which
    // computed a negative/empty slice and silently returned "".
    // Fixed: end_line < start_line is now rejected with a RecoverableError.
    let result = ReadFile
        .call(
            json!({ "path": path, "start_line": 5, "end_line": 2 }),
            &ctx,
        )
        .await;
    assert!(result.is_err(), "end_line < start_line must be rejected");

    // Fresh: equal start/end (single line) is valid, not rejected
    let result = ReadFile
        .call(
            json!({ "path": path, "start_line": 3, "end_line": 3 }),
            &ctx,
        )
        .await
        .unwrap();
    assert!(
        !result["content"].as_str().unwrap().is_empty(),
        "start_line == end_line (single line) must succeed"
    );
}

#[tokio::test]
async fn read_file_missing_errors() {
    let ctx = test_ctx().await;
    let result = ReadFile
        .call(json!({ "path": "/no/such/file.txt" }), &ctx)
        .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn read_file_missing_path_param_errors() {
    let ctx = test_ctx().await;
    let result = ReadFile.call(json!({}), &ctx).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn read_file_caps_large_file_in_exploring_mode() {
    // Files exceeding MAX_INLINE_TOKENS are buffered, not capped+overflowed.
    // This test verifies the buffer path for a large plain-text file.
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("big.txt");
    let content: String = (1..=300)
        .map(|i| format!("line {:04} {}\n", i, "x".repeat(30)))
        .collect();
    std::fs::write(&file, &content).unwrap();

    let result = ReadFile
        .call(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    // Large file should be buffered with a file_id
    assert!(
        result.get("file_id").is_some(),
        "300-line file should be buffered; got: {}",
        result
    );
    let file_id = result["file_id"].as_str().unwrap();
    assert!(file_id.starts_with("@file_"));
    // Full content is stored in the buffer
    let entry = ctx.output_buffer.get(file_id).unwrap();
    assert!(entry.stdout.contains("line 0150"));
}

#[tokio::test]
async fn read_file_small_file_no_overflow() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("small.txt");
    std::fs::write(&file, "line 1\nline 2\nline 3\n").unwrap();

    let result = ReadFile
        .call(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    assert!(result.get("overflow").is_none());
    assert_eq!(result["total_lines"], 3);
}

// ── ReadFile — buffer ref (@tool_*, @cmd_*, @file_*) ─────────────────────

#[tokio::test]
async fn read_file_tool_ref_returns_full_content() {
    let ctx = test_ctx().await;
    let id = ctx
        .output_buffer
        .store_tool("onboarding", "{\"languages\":[\"rust\"]}".to_string());
    let result = ReadFile.call(json!({ "path": id }), &ctx).await.unwrap();
    // @tool_* refs are pretty-printed for readability — the content is expanded JSON,
    // not the original compact form.
    assert_eq!(
        result["content"],
        "{\n  \"languages\": [\n    \"rust\"\n  ]\n}"
    );
}

#[tokio::test]
async fn read_file_cmd_ref_returns_full_content() {
    let ctx = test_ctx().await;
    let id = ctx.output_buffer.store(
        "cargo test".to_string(),
        "ok\n".to_string(),
        String::new(),
        0,
    );
    let result = ReadFile.call(json!({ "path": id }), &ctx).await.unwrap();
    assert_eq!(result["content"], "ok\n");
    assert_eq!(result["total_lines"], 1);
}

#[tokio::test]
async fn read_file_tool_ref_with_line_range() {
    let ctx = test_ctx().await;
    let content = "line1\nline2\nline3\nline4\nline5".to_string();
    let id = ctx.output_buffer.store_tool("symbols", content);
    let result = ReadFile
        .call(json!({ "path": id, "start_line": 2, "end_line": 4 }), &ctx)
        .await
        .unwrap();
    assert_eq!(result["content"], "line2\nline3\nline4");
    assert_eq!(result["total_lines"], 5);
}

#[tokio::test]
async fn read_file_tool_ref_missing_returns_error() {
    let ctx = test_ctx().await;
    let result = ReadFile
        .call(json!({ "path": "@tool_deadbeef" }), &ctx)
        .await;
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("buffer reference not found"), "got: {}", msg);
}

#[tokio::test]
async fn read_file_tool_ref_invalid_line_range_errors() {
    let ctx = test_ctx().await;
    let id = ctx
        .output_buffer
        .store_tool("onboarding", "a\nb\nc".to_string());
    let result = ReadFile
        .call(json!({ "path": id, "start_line": 5, "end_line": 2 }), &ctx)
        .await;
    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("invalid line range"), "got: {}", msg);
}

#[tokio::test]
async fn read_file_buffer_ref_large_range_pages_on_the_same_ref() {
    // Regression test: when a line range read on a @file_* buffer ref extracts
    // content > TOOL_OUTPUT_BUFFER_THRESHOLD, read_file must return a first chunk
    // inline (auto-chunk) on THAT ref, rather than returning zero content or
    // wrapping in a @tool_* envelope — and without minting a second @file_* ref
    // for the slice: every view of a buffer is the buffer's own handle plus lines.
    // Without the original fix, call_content would wrap large inline JSON in
    // a @tool_* envelope — encoding newlines as \n escapes so total_lines
    // counted JSON structure lines (4) and any sub-range with start_line > 4
    // returned empty content.
    let (dir, ctx) = project_ctx().await;

    // Write a file large enough to exceed the inline threshold.
    let big: String = (1..=300)
        .map(|i| format!("line {:04} padding_padding_padding_padd\n", i))
        .collect();
    assert!(
        big.len() > crate::tools::TOOL_OUTPUT_BUFFER_THRESHOLD,
        "test data must exceed threshold ({} bytes), got {}",
        crate::tools::TOOL_OUTPUT_BUFFER_THRESHOLD,
        big.len()
    );
    let path = dir.path().join("big.txt");
    std::fs::write(&path, &big).unwrap();

    // First read: no range — large file gets buffered as @file_*.
    let r1 = ReadFile
        .call(json!({ "path": path.to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    let file_ref = r1["file_id"]
        .as_str()
        .expect("large file should produce @file_* ref on first read")
        .to_string();

    // Second read: ranged read on the @file_* ref — must auto-chunk:
    // return first chunk inline, and continue on the same ref.
    let result = ReadFile
        .call(
            json!({ "path": file_ref, "start_line": 1, "end_line": 300 }),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        result.get("file_id").is_none(),
        "a range of a buffer ref must not mint a second ref; got: {}",
        result
    );
    assert_eq!(
        result["total_lines"].as_u64().unwrap(),
        300,
        "total_lines must reflect content lines, not JSON structure lines"
    );
    // Auto-chunk: must return first chunk inline and signal incomplete.
    assert!(
        result["content"].as_str().is_some(),
        "auto-chunked range must include first chunk of content; got: {}",
        result
    );
    assert_eq!(
        result["complete"], false,
        "must signal incomplete for oversized range; got: {}",
        result
    );
    assert!(
        result["next"].as_str().unwrap_or("").contains(&file_ref),
        "must include a next continuation command on the same ref; got: {}",
        result
    );

    // The original @file_* ref is navigable by sub-range.
    let sub = ReadFile
        .call(
            json!({ "path": file_ref, "start_line": 50, "end_line": 50 }),
            &ctx,
        )
        .await
        .unwrap();
    assert!(
        sub["content"].as_str().unwrap_or("").contains("line 0050"),
        "sub-range on the @file_* ref must return correct content; got: {}",
        sub
    );
}

#[tokio::test]
async fn read_file_buffer_ref_range_auto_chunks() {
    // When a buffer-ref range exceeds inline limit, the response should
    // include the first chunk of content (not zero content), plus
    // complete=false and a next command.
    let (dir, ctx) = project_ctx().await;

    // Write a real file large enough to exceed the inline threshold so the
    // first read buffers it as a @file_* ref.
    // 300 lines × ~40 bytes = ~12 KB, above TOOL_OUTPUT_BUFFER_THRESHOLD (10 KB).
    let content: String = (1..=300)
        .map(|i| format!("line {:04} padding_padding_padding_padd\n", i))
        .collect();
    assert!(
        content.len() > crate::tools::TOOL_OUTPUT_BUFFER_THRESHOLD,
        "test data must exceed threshold"
    );
    let path = dir.path().join("big.txt");
    std::fs::write(&path, &content).unwrap();

    // First read: no range — large file gets buffered as @file_*.
    let r1 = ReadFile
        .call(serde_json::json!({ "path": path.to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    let buf_id = r1["file_id"]
        .as_str()
        .expect("large file should produce @file_* ref on first read")
        .to_string();

    // Second read: ranged read on the @file_* ref — should auto-chunk.
    let result = ReadFile
        .call(
            serde_json::json!({ "path": buf_id, "start_line": 1, "end_line": 300 }),
            &ctx,
        )
        .await
        .unwrap();

    // Must have content (not empty)
    assert!(
        result.get("content").is_some(),
        "should auto-chunk content; got: {result}"
    );
    // Must signal incomplete
    assert_eq!(
        result["complete"], false,
        "should be incomplete; got: {result}"
    );
    // Must have a next command
    let next = result["next"].as_str().expect("should have next command");
    assert!(
        next.contains("start_line="),
        "next should include start_line; got: {next}"
    );

    // No handle is minted for the slice, and none is needed to escape a `@tool_*`
    // re-wrap: the page is sized as the response it returns. That used to be pinned
    // the other way ("the slice is still parked under its own handle — that is what
    // keeps this response small enough", BUG-026), but the page carried the same
    // lines beside that handle, so the store never made it smaller. Shown through
    // the real `call_content`: the agent sees content naming only `buf_id`.
    assert!(
        result.get("file_id").is_none(),
        "a range of a buffer ref must not mint a second ref; got: {result}"
    );
    let before = ctx.output_buffer.handles();
    let blocks = ReadFile
        .call_content(
            serde_json::json!({ "path": buf_id, "start_line": 1, "end_line": 300 }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(
        ctx.output_buffer.handles(),
        before,
        "the read through call_content minted a handle"
    );
    let text = crate::tools::hint_probe::primary_text(&blocks);
    assert!(
        text.contains("line 0001") && !text.contains("@tool_") && !text.contains("Buffer:"),
        "the agent must see the page itself, on {buf_id} alone; got: {text:.300}"
    );

    // But `next` continues against the ORIGINAL ref, in the line numbers
    // `shown_lines` reports. This test reads from line 1, where the ref's frame
    // and the slice's own 1-based frame coincide — which is why it did not catch
    // bug 2026-08-25-run-command-nested-buffer-recursion, where a mid-range read
    // reported `shown_lines: [13, 20]` alongside `next: start_line=9`.
    assert!(
        next.contains(&buf_id),
        "next should continue against the original ref {buf_id}; got: {next}"
    );
    let shown_end = result["shown_lines"][1].as_u64().expect("shown_lines[1]");
    assert!(
        next.contains(&format!("start_line={}", shown_end + 1)),
        "next must resume at shown_lines[1] + 1 = {}; got: {next}",
        shown_end + 1
    );
}

#[tokio::test]
async fn read_file_real_file_range_auto_chunks() {
    let (dir, ctx) = project_ctx().await;

    // Create a file > 10KB (300 × 41 bytes = ~12 KB)
    let content: String = (1..=300)
        .map(|i| format!("line {:04} padding_padding_padding_padd\n", i))
        .collect();
    assert!(
        content.len() > crate::tools::TOOL_OUTPUT_BUFFER_THRESHOLD,
        "test data must exceed threshold"
    );
    std::fs::write(dir.path().join("big.txt"), &content).unwrap();

    let result = ReadFile
        .call(
            serde_json::json!({ "path": "big.txt", "start_line": 1, "end_line": 300 }),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        result.get("content").is_some(),
        "should auto-chunk; got: {result}"
    );
    assert_eq!(result["complete"], false);
    let next = result["next"].as_str().expect("should have next");
    assert!(result["file_id"].as_str().is_some());
    // next uses sub-buffer line numbers
    assert!(
        next.contains("start_line="),
        "next should include continuation; got: {next}"
    );
    // shown_lines reports original file line numbers
    let shown = result["shown_lines"].as_array().unwrap();
    assert_eq!(shown[0], 1);
}

#[tokio::test]
async fn read_file_real_file_range_shown_lines_mid_file() {
    // Verify that shown_lines[0] equals the requested start_line, not always 1.
    // This proves the coordinate mapping is correct.
    let (dir, ctx) = project_ctx().await;

    // 400 lines × 41 bytes = ~16 KB; range 50..=400 = 351 lines × 41 ≈ 14 KB > threshold
    let content: String = (1..=400)
        .map(|i| format!("line {:04} padding_padding_padding_padd\n", i))
        .collect();
    std::fs::write(dir.path().join("big.txt"), &content).unwrap();

    let result = ReadFile
        .call(
            serde_json::json!({ "path": "big.txt", "start_line": 50, "end_line": 400 }),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        result.get("content").is_some(),
        "should auto-chunk; got: {result}"
    );
    let shown = result["shown_lines"].as_array().unwrap();
    assert_eq!(
        shown[0], 50,
        "shown_lines[0] should equal the requested start_line (50), got: {}",
        shown[0]
    );
    let end_val = shown[1].as_u64().unwrap();
    assert!(
        end_val > 50 && end_val < 300,
        "shown_lines[1] should be within the file range; got {end_val}"
    );
}

#[tokio::test]
async fn read_file_full_buffer_auto_chunks() {
    let (dir, ctx) = project_ctx().await;

    // 300 lines × 41 bytes = ~12 KB > TOOL_OUTPUT_BUFFER_THRESHOLD (10 KB)
    let content: String = (1..=300)
        .map(|i| format!("line {:04} padding_padding_padding_padd\n", i))
        .collect();
    assert!(
        content.len() > crate::tools::TOOL_OUTPUT_BUFFER_THRESHOLD,
        "test data must exceed threshold ({} bytes), got {}",
        crate::tools::TOOL_OUTPUT_BUFFER_THRESHOLD,
        content.len()
    );
    // Write a real file so store_file sets source_path to an existing path;
    // otherwise get_with_refresh_flag evicts the entry on the first stat.
    let file_path = dir.path().join("test.txt");
    std::fs::write(&file_path, &content).unwrap();
    let buf_id = ctx
        .output_buffer
        .store_file(file_path.to_string_lossy().into_owned(), content);

    // No start_line/end_line — full buffer read
    let result = ReadFile
        .call(serde_json::json!({ "path": &buf_id }), &ctx)
        .await
        .unwrap();

    assert!(
        result.get("content").is_some(),
        "should auto-chunk; got: {result}"
    );
    assert_eq!(result["complete"], false);
    // next should reference the SAME buffer ID (not re-buffer)
    let next = result["next"].as_str().unwrap();
    assert!(
        next.contains(&buf_id),
        "next should reference original buffer; got: {next}"
    );
}

// ── ReadFile: a source range is served whatever symbol it overlaps ───────

#[tokio::test]
async fn read_file_source_range_is_served_when_symbol_overlaps() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    // .rs extension → detected as Source
    let file = dir.path().join("fixture.rs");
    std::fs::write(
        &file,
        "use std::io;\n\npub fn greet(name: &str) -> String {\n    format!(\"Hello, {}!\", name)\n}\n",
    )
    .unwrap();
    let path = file.to_str().unwrap();

    // Lines 3–5 span the body of `fn greet` exactly.
    let result = ReadFile
        .call(
            json!({ "path": path, "start_line": 3, "end_line": 5 }),
            &ctx,
        )
        .await
        .expect("a range overlapping a symbol body is served");

    assert!(
        result["content"].as_str().unwrap().contains("greet"),
        "the range must return the lines it asked for, got: {result}"
    );
}

#[tokio::test]
async fn read_file_source_range_force_changes_nothing() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("fixture.rs");
    std::fs::write(
        &file,
        "use std::io;\n\npub fn greet(name: &str) -> String {\n    format!(\"Hello, {}!\", name)\n}\n",
    )
    .unwrap();
    let path = file.to_str().unwrap();

    // Same range as above, with force=true: accepted, same content.
    let result = ReadFile
        .call(
            json!({ "path": path, "start_line": 3, "end_line": 5, "force": true }),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        result["content"].as_str().unwrap().contains("greet"),
        "force=true must return the raw content"
    );
}

#[tokio::test]
async fn read_file_source_range_not_blocked_for_imports() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("fixture.rs");
    std::fs::write(
        &file,
        "use std::io;\n\npub fn greet(name: &str) -> String {\n    format!(\"Hello, {}!\", name)\n}\n",
    )
    .unwrap();
    let path = file.to_str().unwrap();

    // Line 1 only (`use std::io;`) — no named symbol body spans it.
    let result = ReadFile
        .call(
            json!({ "path": path, "start_line": 1, "end_line": 1 }),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        result["content"].as_str().unwrap().contains("use std::io"),
        "import-only range must pass through"
    );
}

#[tokio::test]
async fn read_file_source_range_non_source_not_blocked() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    // .toml extension → not a Source file
    let file = dir.path().join("config.toml");
    std::fs::write(&file, "[package]\nname = \"foo\"\nversion = \"0.1.0\"\n").unwrap();
    let path = file.to_str().unwrap();

    let result = ReadFile
        .call(
            json!({ "path": path, "start_line": 1, "end_line": 2 }),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        result["content"].as_str().unwrap().contains("package"),
        "non-source file line range must pass through"
    );
}

// ── Tree (list_dir mode) ─────────────────────────────────────────────────

#[tokio::test]
async fn tree_returns_shallow_entries() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("a.rs"), "").unwrap();
    std::fs::write(dir.path().join("b.rs"), "").unwrap();

    let result = Tree
        .call(json!({ "path": dir.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    let entries: Vec<&str> = result["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().any(|e| e.ends_with("a.rs")));
    assert!(entries.iter().any(|e| e.ends_with("b.rs")));
}

#[tokio::test]
async fn tree_shallow_does_not_descend() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let sub = dir.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(sub.join("deep.rs"), "").unwrap();

    let result = Tree
        .call(
            json!({ "path": dir.path().to_str().unwrap(), "recursive": false }),
            &ctx,
        )
        .await
        .unwrap();

    let entries: Vec<&str> = result["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    // Should see the sub/ directory but not deep.rs inside it
    assert!(!entries.iter().any(|e| e.ends_with("deep.rs")));
}

#[tokio::test]
async fn tree_recursive_descends() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let sub = dir.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(sub.join("deep.rs"), "").unwrap();

    let result = Tree
        .call(
            json!({ "path": dir.path().to_str().unwrap(), "recursive": true }),
            &ctx,
        )
        .await
        .unwrap();

    let entries: Vec<&str> = result["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(entries.iter().any(|e| e.ends_with("deep.rs")));
}

#[tokio::test]
async fn tree_caps_output_in_exploring_mode() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    // Create more files than the default cap (200)
    // We'll use a smaller effective cap by using recursive mode
    // with many nested entries. Simpler: just create 5 files and
    // verify with a small cap that overflow is reported.
    for i in 0..5 {
        std::fs::write(dir.path().join(format!("file_{}.rs", i)), "").unwrap();
    }

    // list_dir uses OutputGuard with max_results=200 by default,
    // which won't trigger for 5 files. But the early-exit logic
    // triggers when entries.len() > max_results. To test overflow,
    // we verify the mechanism works by checking that >200 entries
    // DO produce overflow. Instead, let's verify the non-overflow
    // case works (no overflow key) and that the entries are correct.
    let result = Tree
        .call(json!({ "path": dir.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    let entries = result["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 5);
    assert!(result.get("overflow").is_none());
}

#[tokio::test]
async fn tree_max_depth_limits_descent() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    // depth1/depth2/depth3/deep.rs — should not appear with max_depth=2
    let deep = dir.path().join("depth1").join("depth2").join("depth3");
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::write(deep.join("deep.rs"), "").unwrap();
    std::fs::write(dir.path().join("depth1").join("shallow.rs"), "").unwrap();

    let result = Tree
        .call(
            json!({ "path": dir.path().to_str().unwrap(), "max_depth": 2 }),
            &ctx,
        )
        .await
        .unwrap();

    let entries: Vec<&str> = result["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(entries.iter().any(|e| e.ends_with("shallow.rs")));
    assert!(!entries.iter().any(|e| e.ends_with("deep.rs")));
    // max_depth is explicit — no auto-cap note
    assert!(result.get("depth_capped").is_none());
}

#[tokio::test]
async fn tree_recursive_exploring_caps_at_depth_3() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    // Build a 4-level deep tree
    let deep = dir.path().join("a").join("b").join("c").join("d");
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::write(deep.join("leaf.rs"), "").unwrap();
    std::fs::write(dir.path().join("a").join("b").join("mid.rs"), "").unwrap();

    let result = Tree
        .call(
            json!({ "path": dir.path().to_str().unwrap(), "recursive": true }),
            &ctx,
        )
        .await
        .unwrap();

    let entries: Vec<&str> = result["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    // depth-3 file should appear (a/b/mid.rs is at depth 3 from root)
    assert!(entries.iter().any(|e| e.ends_with("mid.rs")));
    // depth-4 file should be cut off (a/b/c/d/leaf.rs)
    assert!(!entries.iter().any(|e| e.ends_with("leaf.rs")));
    // depth_capped marker should be set
    assert_eq!(result["depth_capped"], json!(3));
}

#[tokio::test]
async fn tree_recursive_focused_no_depth_cap() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let deep = dir.path().join("a").join("b").join("c").join("d");
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::write(deep.join("leaf.rs"), "").unwrap();

    let result = Tree
        .call(
            json!({
                "path": dir.path().to_str().unwrap(),
                "recursive": true,
                "detail_level": "full"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let entries: Vec<&str> = result["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    // In focused mode no depth cap — leaf at depth 4 should appear
    assert!(entries.iter().any(|e| e.ends_with("leaf.rs")));
    assert!(result.get("depth_capped").is_none());
}

// ── Grep ─────────────────────────────────────────────────────────

#[tokio::test]
async fn search_finds_matching_line() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("code.rs"), "fn main() {}\nlet x = 42;\n").unwrap();

    let result = Grep
        .call(
            json!({ "pattern": "fn main", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();

    let matches = flat_matches(&result);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0]["line"], 1);
    assert!(matches[0]["content"].as_str().unwrap().contains("fn main"));
}

#[tokio::test]
async fn search_returns_no_matches_when_absent() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("code.rs"), "fn main() {}").unwrap();

    let result = Grep
        .call(
            json!({ "pattern": "xyz_not_present", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(flat_matches(&result).len(), 0);
}

#[tokio::test]
async fn search_respects_limit() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let content = (0..20)
        .map(|i| format!("match_{}", i))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(dir.path().join("data.txt"), &content).unwrap();

    let result = Grep
        .call(
            json!({
                "pattern": "match_",
                "path": dir.path().to_str().unwrap(),
                "limit": 5
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(flat_matches(&result).len(), 5);
}

#[tokio::test]
async fn search_invalid_regex_errors() {
    // `foo|[invalid` — has alternation (is_regex_like=true) AND unclosed `[`,
    // so it should remain a RecoverableError rather than falling back to literal.
    let (dir, ctx) = project_ctx().await;
    let err = Grep
        .call(
            json!({ "pattern": "foo|[invalid", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap_err();
    assert!(
        err.downcast_ref::<RecoverableError>().is_some(),
        "invalid regex should be RecoverableError, not a hard error"
    );
}

#[tokio::test]
async fn search_missing_pattern_errors() {
    let ctx = test_ctx().await;
    let result = Grep.call(json!({}), &ctx).await;
    assert!(result.is_err());
}

// ── CreateFile ────────────────────────────────────────────────────────────

#[tokio::test]
async fn create_text_file_writes_content() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("new.txt");

    let result = CreateFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "content": "hello file"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "hello file");
}

#[tokio::test]
async fn create_file_accepts_file_path_alias() {
    // LLMs habitually reach for `file_path` (the native Write/Read signature).
    // create_file accepts it as an alias for `path` rather than forcing a retry.
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("aliased.txt");

    let result = CreateFile
        .call(
            json!({
                "file_path": file.to_str().unwrap(),
                "content": "via alias"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "via alias");
}

/// Task 3's `normalization_precedes_the_write_path_capture` proves the ORDERING
/// (normalize-then-capture) with a fixture tool that hand-declares an alias. It
/// cannot prove `create_file` itself benefits, because `CreateFile::param_aliases`
/// still returned `&[]` at that point in the plan (Task 4/5's job). Drive the real
/// `CreateFile` through `call_content` — never `call()` directly, since normalization
/// lives at the `call_content` boundary and a direct `call()` test would pass or fail
/// for reasons unrelated to alias wiring; `call()` has its own redundant fallback that
/// would resolve `file_path` on its own regardless of `param_aliases()` wiring.
///
/// Regression this guards: before `CreateFile::param_aliases()` returned
/// `crate::fs::PATH_PARAM_ALIAS_MAP`, `call_content`'s `write_path` capture read the
/// literal key `"path"` before normalization ever ran, so a `file_path`-only call lost
/// its `rel_path` write-path annotation silently (the write itself still succeeded).
/// A relative path is used deliberately, so `annotate_write_path` files it under
/// `rel_path` rather than `abs_path`.
#[tokio::test]
async fn create_file_via_alias_still_carries_the_write_path_annotation() {
    let (dir, ctx) = project_ctx().await;
    let rel = "aliased-annotated.txt";

    let out = CreateFile
        .call_content(
            json!({
                "file_path": rel,
                "content": "via alias, annotated"
            }),
            &ctx,
        )
        .await
        .unwrap();
    let text = out[0].as_text().map(|t| t.text.clone()).unwrap_or_default();
    let val: serde_json::Value =
        serde_json::from_str(&text).expect("a write result must round-trip as JSON");

    assert_eq!(
        val.get("rel_path").and_then(|v| v.as_str()),
        Some(rel),
        "a create_file(file_path=…) call must still carry the write-path annotation \
             once normalization runs ahead of the capture; got {val}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join(rel)).unwrap(),
        "via alias, annotated"
    );
}

#[tokio::test]
async fn edit_file_accepts_file_path_alias() {
    // Same `file_path` alias support on the sibling write tool.
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("edit_me.txt");
    std::fs::write(&file, "before").unwrap();

    let result = EditFile
        .call(
            json!({
                "file_path": file.to_str().unwrap(),
                "old_string": "before",
                "new_string": "after"
            }),
            &ctx,
        )
        .await;

    assert!(result.is_ok(), "edit_file via file_path alias: {result:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "after");
}

#[tokio::test]
async fn create_text_file_creates_parent_dirs() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("a").join("b").join("deep.txt");

    CreateFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "content": "nested"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(std::fs::read_to_string(&file).unwrap(), "nested");
}

#[tokio::test]
async fn create_text_file_missing_params_errors() {
    let ctx = test_ctx().await;
    assert!(CreateFile.call(json!({}), &ctx).await.is_err());
    let outside = std::env::temp_dir().join("nonexistent_xplat_test");
    let outside_str = outside.to_str().unwrap();
    assert!(CreateFile
        .call(json!({ "path": outside_str }), &ctx)
        .await
        .is_err());
}

#[tokio::test]
async fn create_file_refuses_to_overwrite_by_default() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("existing.txt");
    std::fs::write(&file, "original").unwrap();

    let result = CreateFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "content": "new content"
            }),
            &ctx,
        )
        .await;

    assert!(result.is_err(), "must refuse to overwrite");
    let contents = std::fs::read_to_string(&file).unwrap();
    assert_eq!(contents, "original", "file must be untouched");
}

#[tokio::test]
async fn create_file_overwrites_with_explicit_flag() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("existing.txt");
    std::fs::write(&file, "original").unwrap();

    CreateFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "content": "new content",
                "overwrite": true
            }),
            &ctx,
        )
        .await
        .unwrap();

    let contents = std::fs::read_to_string(&file).unwrap();
    assert_eq!(contents, "new content");
}

/// A new file whose content starts with `#!` is a script: the agent that writes one means to run
/// it, so the file is executable and the answer says so in one line.
/// `docs/boxes/quality/frictions/2026-12-14-create-file-writes-a-script-without-the-executable-bit-and.md`
#[cfg(unix)]
#[tokio::test]
async fn create_file_makes_a_new_script_executable_and_says_so() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("run.sh");

    let answer = CreateFile
        .call(
            json!({"path": file.to_str().unwrap(), "content": "#!/usr/bin/env bash\necho hi\n"}),
            &ctx,
        )
        .await
        .unwrap();

    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_ne!(mode & 0o100, 0, "the owner can execute it, mode {mode:o}");
    let note = answer["note"].as_str().unwrap_or_default();
    assert!(
        note.contains("executable") && note.contains("#!"),
        "{answer}"
    );
    assert_eq!(answer["status"], "ok", "{answer}");
}

/// A file with no `#!` is data or source: it keeps the mode of any new file, and the answer is the
/// short one.
#[cfg(unix)]
#[tokio::test]
async fn create_file_leaves_a_file_without_a_shebang_not_executable() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("notes.sh");

    let answer = CreateFile
        .call(
            json!({"path": file.to_str().unwrap(), "content": "echo hi\n"}),
            &ctx,
        )
        .await
        .unwrap();

    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o111, 0, "no execute bit, mode {mode:o}");
    assert!(answer.get("note").is_none(), "{answer}");
}

/// A leaf symlink to a file outside the project, as a `create_file` target with `overwrite`.
/// `docs/issues/archive/2026-10-17-write-allowlist-canonicalizes-only-the-parent-so-a-leaf-symlink-or-a-missing-subdir-escapes.md`
/// recorded that only `edit_file` had been run against one. `create_file` reads the existing
/// target (through the link) for its shrink guard, then writes through `atomic_write`, whose
/// rename replaces the link: the victim keeps its bytes, the in-project path becomes a
/// regular file. A DANGLING leaf link must not make the write create the file it names.
#[cfg(unix)]
#[tokio::test]
async fn create_file_overwrite_on_a_leaf_symlink_replaces_the_link_and_spares_the_victim() {
    let (dir, ctx) = project_ctx().await;
    let outside = tempfile::tempdir().unwrap();
    let victim = outside.path().join("victim.txt");
    std::fs::write(&victim, "ORIGINAL OUTSIDE CONTENT").unwrap();
    let leaf = dir.path().join("leaf.txt");
    std::os::unix::fs::symlink(&victim, &leaf).unwrap();

    CreateFile
        .call(
            json!({
                "path": leaf.to_str().unwrap(),
                "content": "ORIGINAL OUTSIDE CONTENT, now edited",
                "overwrite": true
            }),
            &ctx,
        )
        .await
        .expect("an in-project leaf link is an allowed target");

    assert_eq!(
        std::fs::read_to_string(&victim).unwrap(),
        "ORIGINAL OUTSIDE CONTENT",
        "create_file wrote THROUGH the leaf symlink into a file outside the project"
    );
    assert!(std::fs::symlink_metadata(&leaf)
        .unwrap()
        .file_type()
        .is_file());
    assert_eq!(
        std::fs::read_to_string(&leaf).unwrap(),
        "ORIGINAL OUTSIDE CONTENT, now edited"
    );

    // Dangling: nothing exists at the link's destination, and none may appear.
    let never = outside.path().join("never-created.txt");
    let dangling = dir.path().join("dangling.txt");
    std::os::unix::fs::symlink(&never, &dangling).unwrap();
    CreateFile
        .call(
            json!({
                "path": dangling.to_str().unwrap(),
                "content": "x",
                "overwrite": true
            }),
            &ctx,
        )
        .await
        .expect("a dangling in-project leaf link is an allowed target; the call must succeed");
    assert!(
        never.symlink_metadata().is_err(),
        "create_file created {never:?} through a dangling leaf symlink"
    );
    assert!(
        std::fs::symlink_metadata(&dangling)
            .unwrap()
            .file_type()
            .is_file(),
        "the dangling link must be replaced by a regular file"
    );
    assert_eq!(std::fs::read_to_string(&dangling).unwrap(), "x");
}

/// A leaf link to an outside file that is in NO write root and is not deny-listed, as a
/// `create_file` target. The write replaces the link, so nothing is written at the end and no
/// approval is offered or granted: on the branch before this policy, the same call returned a
/// `pending_ack` whose replay approved the END's directory (`pw -> /etc/passwd` ended with `/etc`
/// a session write root). The end is `/dev/null`: outside every root (the temp dir is one), not
/// deny-listed. The assertions that discriminate a write-through are the file type of the link (a
/// write-through would leave a link) and the absence of an ack; the end is a device, so its own
/// content could not show one.
#[cfg(unix)]
#[tokio::test]
async fn create_file_on_a_leaf_link_to_an_outside_file_replaces_the_link_and_grants_nothing() {
    let (dir, ctx) = project_ctx().await;
    let leaf = dir.path().join("pw");
    std::os::unix::fs::symlink("/dev/null", &leaf).unwrap();

    let result = CreateFile
        .call(
            json!({
                "path": leaf.to_str().unwrap(),
                "content": "replaced",
                "overwrite": true
            }),
            &ctx,
        )
        .await
        .expect("a link in the project is a legal target for a writer that replaces it");

    assert!(
        result.get("pending_ack").is_none(),
        "no approval may be offered for the end of a link that is replaced: {result}"
    );
    assert!(
        ctx.agent.session_write_roots_snapshot().await.is_empty(),
        "nothing may have been approved"
    );
    assert!(
        std::fs::symlink_metadata(&leaf)
            .unwrap()
            .file_type()
            .is_file(),
        "the link must have been replaced by a regular file"
    );
    assert_eq!(std::fs::read_to_string(&leaf).unwrap(), "replaced");
}

#[tokio::test]
async fn create_file_refuses_overwrite_shrink_without_force() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("existing.txt");
    let cases = [
        ("x".repeat(400), "tiny".to_string(), "bytes"),
        ("abcdefghijk\n".repeat(20), "y".repeat(250), "lines"),
    ];
    for (original, replacement, dimension) in cases {
        std::fs::write(&file, &original).unwrap();
        for force in [None, Some(false)] {
            let mut input = json!({
                "path": file.to_str().unwrap(), "content": replacement, "overwrite": true
            });
            if let Some(force) = force {
                input["force"] = json!(force);
            }
            let err = CreateFile
                .call(input, &ctx)
                .await
                .expect_err("overwrite=true must not authorise accidental shrink")
                .to_string();
            assert!(
                err.contains("shrink guard") && err.contains("force=true"),
                "{err}"
            );
            assert!(err.contains(dimension), "{err}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
        }
    }
}

#[tokio::test]
async fn create_file_force_allows_shrink_but_does_not_authorise_overwrite() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("existing.txt");
    let original = "original content\n".repeat(30);
    std::fs::write(&file, &original).unwrap();
    let err = CreateFile
        .call(
            json!({
                "path": file.to_str().unwrap(), "content": "tiny", "force": true
            }),
            &ctx,
        )
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("file already exists"), "{err}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
    CreateFile
        .call(
            json!({
                "path": file.to_str().unwrap(), "content": "tiny", "overwrite": true, "force": true
            }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "tiny");
}

#[tokio::test]
async fn create_file_accepts_a_proportionate_overwrite_without_force() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("existing.txt");
    let original = "original content\n".repeat(30);
    let replacement = "replacement content\n".repeat(30);
    std::fs::write(&file, original).unwrap();
    CreateFile
        .call(
            json!({
                "path": file.to_str().unwrap(), "content": replacement, "overwrite": true
            }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), replacement);
}

// ── Tree (glob mode) ─────────────────────────────────────────────────

#[tokio::test]
async fn tree_glob_matches_pattern() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("foo.rs"), "").unwrap();
    std::fs::write(dir.path().join("bar.rs"), "").unwrap();
    std::fs::write(dir.path().join("baz.txt"), "").unwrap();

    let result = Tree
        .call(
            json!({
                "glob": "*.rs",
                "path": dir.path().to_str().unwrap()
            }),
            &ctx,
        )
        .await
        .unwrap();

    let files = result["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    assert!(files.iter().all(|f| f.as_str().unwrap().ends_with(".rs")));
}

#[tokio::test]
async fn tree_glob_recursive() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let sub = dir.path().join("src");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(sub.join("lib.rs"), "").unwrap();
    std::fs::write(dir.path().join("main.rs"), "").unwrap();

    let result = Tree
        .call(
            json!({
                "glob": "**/*.rs",
                "path": dir.path().to_str().unwrap()
            }),
            &ctx,
        )
        .await
        .unwrap();

    let files = result["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
}

#[tokio::test]
async fn tree_glob_respects_limit() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    for i in 0..10 {
        std::fs::write(dir.path().join(format!("f{}.rs", i)), "").unwrap();
    }

    let result = Tree
        .call(
            json!({
                "glob": "*.rs",
                "path": dir.path().to_str().unwrap(),
                "limit": 3
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["files"].as_array().unwrap().len(), 3);
    assert_eq!(result["total"], 3);
}

#[tokio::test]
async fn tree_glob_no_matches() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("readme.md"), "").unwrap();

    let result = Tree
        .call(
            json!({
                "glob": "*.rs",
                "path": dir.path().to_str().unwrap()
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["files"].as_array().unwrap().len(), 0);
}

// ── Tree (list_dir mode) .git exclusion ─────────────────────────────────

#[tokio::test]
async fn tree_recursive_excludes_git() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();

    // Create a fake .git/ directory with typical contents
    let git_dir = dir.path().join(".git");
    std::fs::create_dir(&git_dir).unwrap();
    std::fs::create_dir(git_dir.join("objects")).unwrap();
    std::fs::write(git_dir.join("objects").join("abc123"), "blob").unwrap();
    std::fs::create_dir(git_dir.join("hooks")).unwrap();
    std::fs::write(git_dir.join("hooks").join("pre-commit"), "#!/bin/sh").unwrap();
    std::fs::write(git_dir.join("HEAD"), "ref: refs/heads/main").unwrap();

    // Create real project files
    let src_dir = dir.path().join("src");
    std::fs::create_dir(&src_dir).unwrap();
    std::fs::write(src_dir.join("main.rs"), "fn main() {}").unwrap();
    std::fs::write(dir.path().join("Cargo.toml"), "[package]").unwrap();

    let result = Tree
        .call(
            json!({ "path": dir.path().to_str().unwrap(), "recursive": true }),
            &ctx,
        )
        .await
        .unwrap();

    let entries: Vec<&str> = result["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();

    // Should contain real project files
    assert!(
        entries.iter().any(|e| e.ends_with("main.rs")),
        "should contain main.rs, got: {:?}",
        entries
    );
    assert!(
        entries.iter().any(|e| e.ends_with("Cargo.toml")),
        "should contain Cargo.toml, got: {:?}",
        entries
    );

    // Should NOT contain any .git/ entries
    assert!(
        !entries.iter().any(|e| e.contains(".git")),
        ".git/ entries should be excluded, got: {:?}",
        entries
    );
}
#[tokio::test]
async fn search_for_pattern_skips_hidden_dirs() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();

    // Create a normal source file with a match
    std::fs::write(dir.path().join("main.rs"), "fn hello() {}").unwrap();

    // Create a hidden .worktrees/ dir with the same pattern — should be skipped
    let wt_dir = dir.path().join(".worktrees").join("feature");
    std::fs::create_dir_all(&wt_dir).unwrap();
    std::fs::write(wt_dir.join("lib.rs"), "fn hello() {}").unwrap();

    let result = Grep
        .call(
            json!({ "pattern": "fn hello", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();

    let matches = flat_matches(&result);
    let files: Vec<&str> = matches
        .iter()
        .map(|v| v["file"].as_str().unwrap())
        .collect();

    assert!(
        files.iter().any(|f| f.ends_with("main.rs")),
        "should find match in main.rs"
    );
    assert!(
        !files.iter().any(|f| f.contains(".worktrees")),
        ".worktrees/ should be excluded, got: {:?}",
        files
    );
}

#[tokio::test]
async fn tree_glob_skips_hidden_dirs() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();

    // Normal file
    std::fs::write(dir.path().join("main.rs"), "").unwrap();

    // Same pattern inside a hidden .claude/worktrees/ dir — should be skipped
    let wt_dir = dir.path().join(".claude").join("worktrees").join("branch");
    std::fs::create_dir_all(&wt_dir).unwrap();
    std::fs::write(wt_dir.join("main.rs"), "").unwrap();

    let result = Tree
        .call(
            json!({ "glob": "**/*.rs", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();

    let files: Vec<&str> = result["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();

    assert_eq!(
        files.len(),
        1,
        "only main.rs should match, got: {:?}",
        files
    );
    assert!(
        files[0].ends_with("main.rs"),
        "expected main.rs, got: {:?}",
        files
    );
}

// ── Security: Input Validation ────────────────────────────────────────────

#[tokio::test]
async fn read_file_missing_path_errors() {
    let ctx = test_ctx().await;
    let result = ReadFile.call(json!({}), &ctx).await;
    assert!(result.is_err(), "read_file without path should error");
}

#[tokio::test]
async fn read_file_empty_path_errors() {
    let ctx = test_ctx().await;
    let result = ReadFile.call(json!({ "path": "" }), &ctx).await;
    assert!(result.is_err(), "read_file with empty path should error");
}

#[test]
fn reindent_shifts_base_indent() {
    let new = "    let x = 1;\n    let y = 2;";
    let out = reindent_block(new, "    ", "        ");
    assert_eq!(out, "        let x = 1;\n        let y = 2;");
}

#[test]
fn reindent_preserves_relative_deeper_indent() {
    let new = "    if c {\n        body()\n    }";
    let out = reindent_block(new, "    ", "        ");
    assert_eq!(out, "        if c {\n            body()\n        }");
}

#[test]
fn reindent_blank_lines_stay_blank() {
    let new = "    a\n\n    b";
    let out = reindent_block(new, "    ", "  ");
    assert_eq!(out, "  a\n\n  b");
}

#[test]
fn nearest_window_returns_best_ratio_region() {
    let content = "alpha\nlet x = 1;\nlet y = 9;\nomega\n";
    let old = "let x = 1;\nlet y = 2;"; // line 1 matches, line 2 differs
    let (s, e, text) = nearest_window_hint(content, old).unwrap();
    assert_eq!((s, e), (2, 3));
    assert_eq!(text, "let x = 1;\nlet y = 9;");
}

/// A one-line `old_string` with one wrong character shares no line with the file, so the score
/// by equal lines is 0. The hint must still find the line by its characters: 82 of the 113
/// `edit_stale_match` refusals of 30 days that carried no `Nearest content` had a one-line
/// `old_string`.
#[test]
fn nearest_window_finds_a_one_line_slip_by_its_characters() {
    let content = "alpha\n    let x = 1;\nomega\n";
    let (s, e, text) = nearest_window_hint(content, "let y = 1;").unwrap();
    assert_eq!((s, e), (2, 2));
    assert_eq!(text, "    let x = 1;");
    // a slip inside a longer line: the fragment is the part that is close
    let content = "alpha\nfn run() { let x = 1; go(x); }\nomega\n";
    let (s, e, _) = nearest_window_hint(content, "let y = 1; go(x);").unwrap();
    assert_eq!((s, e), (2, 2));
}

#[test]
fn nearest_window_is_none_for_text_that_is_nowhere_near() {
    assert_eq!(
        nearest_window_hint("alpha\nbeta\n", "completely different text"),
        None
    );
    assert_eq!(nearest_window_hint("alpha\nbeta\n", "let y = 1;"), None);
}

/// A blank line of `old_string` equals every blank line of the file. It must not score, and a
/// tie between windows goes to the one whose text is closer, not to the first.
/// `docs/boxes/quality/frictions/2026-12-17-edit-file-nearest-content-hint-shows-blank-lines-when-old.md`
#[test]
fn nearest_window_ignores_blank_lines_in_the_score_and_breaks_a_tie_by_text() {
    let content = "fn f() {\n}\n\n\nfn g() {\n    a();\n    b();\n}\n";
    let (s, e, text) = nearest_window_hint(content, "    a();\n\n    b();").unwrap();
    assert_eq!((s, e), (6, 8), "got lines {s}-{e}: {text:?}");
    assert!(text.contains("a();") && text.contains("b();"));
}

#[test]
fn best_fragment_finds_the_closest_part_of_a_line() {
    let n: Vec<char> = "abc".chars().collect();
    let h: Vec<char> = "xxabdyy".chars().collect();
    // one substitution: the fragment is `abd`, not the shorter `ab`
    assert_eq!(best_fragment(&n, &h), Some((1, 2, 5)));
    let h: Vec<char> = "zzabczz".chars().collect();
    assert_eq!(best_fragment(&n, &h), Some((0, 2, 5)));
}

/// The characters of a one-line slip are named against the part of the line that is close.
#[test]
fn differing_characters_line_names_a_slip_in_part_of_a_line() {
    let line = differing_characters_line("let y = 1;", 2, "    let x = 1;").unwrap();
    assert_eq!(
        line,
        "Differs at line 2: the file has \"let x = 1\" where old_string has \"let y = 1\""
    );
}

/// A refusal for a one-line slip carries the nearest line and the differing characters, on the
/// single-edit and on the batch path.
#[tokio::test]
async fn a_one_line_slip_refusal_names_the_line_and_the_characters() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("m.txt");
    std::fs::write(&path, "fn a() {\n    let x = 1;\n}\n").unwrap();
    let p = path.to_str().unwrap();
    let nearest = "Nearest content at lines 2-2:\n    let x = 1;";
    let diff = "Differs at line 2: the file has \"let x = 1\" where old_string has \"let y = 1\"";

    let single = EditFile
        .call(
            json!({"path": p, "old_string": "let y = 1;", "new_string": "z"}),
            &ctx,
        )
        .await
        .expect_err("a slip is a miss");
    let msg = format!("{single:#}");
    assert!(msg.contains(nearest), "single path, got: {msg}");
    assert!(msg.contains(diff), "single path, got: {msg}");

    let batch = EditFile
        .call(
            json!({"path": p, "edits": [{"old_string": "let y = 1;", "new_string": "z"}]}),
            &ctx,
        )
        .await
        .expect_err("a slip is a miss in batch mode");
    let msg = format!("{batch:#}");
    assert!(
        msg.contains(nearest) && msg.contains(diff),
        "batch path, got: {msg}"
    );
}

#[tokio::test]
async fn create_text_file_missing_params_detailed_errors() {
    let ctx = test_ctx().await;
    // Missing path
    let result = CreateFile.call(json!({ "content": "hello" }), &ctx).await;
    assert!(
        result.is_err(),
        "create_text_file without path should error"
    );

    // Missing content
    let outside = std::env::temp_dir().join("nonexistent_xplat_test.txt");
    let outside_str = outside.to_str().unwrap();
    let result = CreateFile.call(json!({ "path": outside_str }), &ctx).await;
    assert!(
        result.is_err(),
        "create_text_file without content should error"
    );
}

#[tokio::test]
async fn search_for_pattern_missing_pattern_errors() {
    let ctx = test_ctx().await;
    let result = Grep.call(json!({}), &ctx).await;
    assert!(
        result.is_err(),
        "search_for_pattern without pattern should error"
    );
}

#[tokio::test]
async fn tree_without_glob_falls_back_to_list_dir() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "").unwrap();
    let result = Tree
        .call(json!({ "path": dir.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    assert!(
        result.get("entries").is_some(),
        "no glob -> list_dir shape with entries; got: {result}"
    );
    assert!(result.get("files").is_none());
}

#[tokio::test]
async fn search_for_pattern_invalid_regex_errors() {
    // `bar|[invalid(` — has alternation (is_regex_like=true) AND both unclosed `[` and `(`,
    // so it should remain a RecoverableError rather than falling back to literal.
    let (dir, ctx) = project_ctx().await;
    let err = Grep
        .call(
            json!({ "pattern": "bar|[invalid(", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap_err();
    assert!(
        err.downcast_ref::<RecoverableError>().is_some(),
        "invalid regex should be RecoverableError, not a hard error"
    );
}

#[tokio::test]
async fn read_file_nonexistent_errors_gracefully() {
    let ctx = test_ctx().await;
    let result = ReadFile
        .call(json!({ "path": "/nonexistent/path/file.txt" }), &ctx)
        .await;
    assert!(result.is_err());
    // Error should not panic, just return Err
}
// BUG-005 regression: read_file on a directory path must return RecoverableError,
// not a hard anyhow error. A hard error aborts sibling parallel tool calls in Claude Code.
#[tokio::test]
async fn read_file_directory_path_returns_recoverable_error() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    // Pass the directory itself as the path — not a file inside it.
    let result = ReadFile
        .call(json!({ "path": dir.path().to_str().unwrap() }), &ctx)
        .await;
    let err = result.unwrap_err();
    assert!(
        err.downcast_ref::<RecoverableError>().is_some(),
        "read_file on a directory must be RecoverableError (not a hard error); got: {err}"
    );
    let rec = err.downcast_ref::<RecoverableError>().unwrap();
    assert!(
        rec.message.contains("directory"),
        "error message should mention 'directory'; got: {}",
        rec.message
    );
    assert!(
        rec.hint().unwrap_or("").contains("tree"),
        "hint should suggest tree; got: {:?}",
        rec.hint()
    );
}

#[tokio::test]
async fn read_file_binary_content_does_not_panic() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("binary.bin");
    std::fs::write(&file, b"\x00\x01\x02\xff\xfe").unwrap();

    // Binary file should produce a RecoverableError, not a fatal error or panic
    let result = ReadFile
        .call(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await;
    let err = result.unwrap_err();
    assert!(
        err.downcast_ref::<RecoverableError>().is_some(),
        "binary file error should be RecoverableError, got: {err}"
    );
    assert!(
        err.to_string().contains("non-UTF-8"),
        "error should mention non-UTF-8, got: {err}"
    );
}

#[cfg_attr(
    target_os = "windows",
    ignore = "test passes /nonexistent/directory; Tree validates against project root differently on Windows. See docs/issues/archive/2026-05-24-ci-windows-test-portability-rot.md"
)]
#[tokio::test]
async fn tree_nonexistent_path_errors() {
    let ctx = test_ctx().await;
    let err = Tree
        .call(json!({ "path": "/nonexistent/directory" }), &ctx)
        .await
        .expect_err("a missing path is an error, not an empty listing (Albert's A-005)");
    assert!(err.to_string().contains("path not found"), "got: {err}");
}

#[tokio::test]
async fn search_for_pattern_limit_respected() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    // Create a file with many matching lines
    let content = (0..100)
        .map(|i| format!("match_{}", i))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(dir.path().join("many.txt"), &content).unwrap();

    let result = Grep
        .call(
            json!({
                "pattern": "match_",
                "path": dir.path().to_str().unwrap(),
                "limit": 5
            }),
            &ctx,
        )
        .await
        .unwrap();
    let matches = flat_matches(&result);
    assert_eq!(matches.len(), 5, "limit should be respected");
}

#[tokio::test]
async fn search_for_pattern_single_file_path() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("spec.md");
    std::fs::write(
        &file_path,
        "# Notifications\nPush notifications are sent via FCM.\nEmail alerts are also supported.\n",
    )
    .unwrap();

    // Pass a file path, not a directory
    let result = Grep
        .call(
            json!({
                "pattern": "notification|push",
                "path": file_path.to_str().unwrap(),
                "limit": 40
            }),
            &ctx,
        )
        .await
        .unwrap();
    let matches = flat_matches(&result);
    assert!(
        !matches.is_empty(),
        "search_for_pattern should work with a single file path"
    );
}

// ── Security: Path Sandboxing ─────────────────────────────────────────

#[tokio::test]
async fn read_file_denies_ssh_key() {
    let ctx = test_ctx().await;
    if let Ok(home) = std::env::var("HOME") {
        let ssh_path = format!("{}/.ssh/id_rsa", home);
        let result = ReadFile.call(json!({ "path": &ssh_path }), &ctx).await;
        assert!(result.is_err(), "read of ~/.ssh/id_rsa should be denied");
    }
}

#[tokio::test]
async fn create_file_outside_project_returns_pending_ack() {
    let (_dir, ctx) = project_ctx().await;
    let result = CreateFile
        .call(
            json!({ "path": "/var/outside_ce_test/evil.rs", "content": "evil code" }),
            &ctx,
        )
        .await
        .expect("out-of-scope write should return Ok(pending_ack), not Err");
    let handle = result["pending_ack"].as_str().expect("pending_ack handle");
    assert!(handle.starts_with("@ack_"), "got: {result}");
    // Content preserved server-side — not discarded.
    let stored = ctx.output_buffer.get_pending_write(handle).unwrap();
    assert_eq!(stored.input["content"], json!("evil code"));
    // Nothing was written.
    assert!(!std::path::Path::new("/var/outside_ce_test/evil.rs").exists());
}

#[tokio::test]
async fn create_file_ack_replay_writes_and_approves_dir() {
    let (_dir, ctx) = project_ctx().await;
    // A real, writable directory that is approvable. Mint the handle directly
    // (a path under the system temp dir is already allowed, so it would not
    // trigger capture -- minting directly exercises the replay path).
    let ext = tempfile::tempdir().unwrap();
    let target = ext.path().join("plan.md");
    let handle = ctx.output_buffer.store_pending_write(
        "create_file".to_string(),
        json!({ "path": target.to_str().unwrap(), "content": "300 lines of plan" }),
        ext.path().to_path_buf(),
    );

    let result = CreateFile
        .call(json!({ "path": handle }), &ctx)
        .await
        .expect("replay should succeed");
    assert_eq!(result["status"], "ok");
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "300 lines of plan"
    );

    let roots = ctx.agent.session_write_roots_snapshot().await;
    assert!(
        roots.iter().any(|r| r == ext.path()),
        "dir approved: {roots:?}"
    );
}

#[tokio::test]
async fn create_file_within_project_works() {
    let (dir, ctx) = project_ctx().await;
    let result = CreateFile
        .call(
            json!({
                "path": dir.path().join("new_file.txt").to_str().unwrap(),
                "content": "hello"
            }),
            &ctx,
        )
        .await;
    assert!(result.is_ok());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("new_file.txt")).unwrap(),
        "hello"
    );
}

#[tokio::test]
async fn write_requires_active_project() {
    let ctx = test_ctx().await;
    let outside = std::env::temp_dir().join("nonexistent_xplat_test.txt");
    let outside_str = outside.to_str().unwrap();
    let result = CreateFile
        .call(json!({ "path": outside_str, "content": "hi" }), &ctx)
        .await;
    assert!(result.is_err(), "write without active project should error");
}

// ── ReDoS Prevention ─────────────────────────────────────────────────

#[tokio::test]
async fn search_for_pattern_huge_regex_rejected() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("file.txt"), "hello").unwrap();

    // Build a regex that exceeds the 1MB compiled NFA size limit
    let huge_pattern = format!("({})", "a?".repeat(100_000));
    let err = Grep
        .call(
            json!({
                "pattern": huge_pattern,
                "path": dir.path().to_str().unwrap()
            }),
            &ctx,
        )
        .await
        .unwrap_err();
    assert!(
        err.downcast_ref::<RecoverableError>().is_some(),
        "size-limit rejection must be RecoverableError so parallel sibling calls are not aborted"
    );
}

#[tokio::test]
async fn read_file_tags_project_source() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "hello world").unwrap();

    let tool = ReadFile;
    let result = tool
        .call(json!({ "path": "test.txt" }), &ctx)
        .await
        .unwrap();
    // "project" source is the default — omitted to reduce noise
    assert!(
        result["source"].is_null(),
        "source should be omitted for project files"
    );
}

// ── ReadFile source code gate ────────────────────────────────────────────

#[tokio::test]
async fn read_file_allows_source_code_files() {
    // Source files are no longer blocked — small ones return content directly,
    // large ones are buffered. This replaces the old read_file_blocks_source_code_files test.
    let (dir, ctx) = project_ctx().await;
    let rs_file = dir.path().join("main.rs");
    std::fs::write(&rs_file, "fn main() {}\n").unwrap();

    let result = ReadFile
        .call(json!({ "path": rs_file.to_str().unwrap() }), &ctx)
        .await;
    assert!(
        result.is_ok(),
        "read_file should now allow .rs files: {:?}",
        result.err()
    );
    assert!(
        result.unwrap()["content"]
            .as_str()
            .unwrap()
            .contains("fn main"),
        "content should be returned"
    );
}

#[tokio::test]
async fn read_file_allows_non_source_files() {
    let (dir, ctx) = project_ctx().await;
    let toml_file = dir.path().join("config.toml");
    std::fs::write(&toml_file, "key = \"value\"\n").unwrap();

    let result = ReadFile
        .call(json!({ "path": toml_file.to_str().unwrap() }), &ctx)
        .await;
    assert!(result.is_ok(), "read_file should allow .toml files");
}

#[tokio::test]
async fn edit_file_replace_all_on_markdown_passes_through() {
    // Regression for docs/issues/archive/2026-05-18-edit-file-replace-all-on-markdown-rejected.md
    // The .md gate must allow replace_all=true (file-wide find/replace), since
    // edit_markdown's heading-scoped editor adds friction without safety for that case.
    let (dir, ctx) = project_ctx().await;
    let md_file = dir.path().join("doc.md");
    std::fs::write(&md_file, "# Doc\n\nold-id\n\n## Section\n\nold-id again\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": md_file.to_str().unwrap(),
                "old_string": "old-id",
                "new_string": "new-id",
                "replace_all": true,
            }),
            &ctx,
        )
        .await;
    assert!(
        result.is_ok(),
        "edit_file(replace_all=true) on .md must pass through: {:?}",
        result
    );
    let body = std::fs::read_to_string(&md_file).unwrap();
    assert!(!body.contains("old-id"), "old-id should be gone: {body}");
    assert_eq!(body.matches("new-id").count(), 2);
}

#[tokio::test]
async fn edit_file_single_replace_on_markdown_no_longer_gated() {
    // Since edit_markdown folded into edit_file (Task 8), plain old_string/new_string
    // edits work uniformly regardless of extension and regardless of replace_all —
    // only heading/action/heading-addressed edits[] trip the markdown
    // redirect. This is the negation of the old gate this test used to assert.
    let (dir, ctx) = project_ctx().await;
    let md_file = dir.path().join("doc.md");
    std::fs::write(&md_file, "# Doc\n\nold-id\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": md_file.to_str().unwrap(),
                "old_string": "old-id",
                "new_string": "new-id",
            }),
            &ctx,
        )
        .await;
    assert!(
        result.is_ok(),
        "edit_file without replace_all on .md should no longer be gated: {:?}",
        result
    );
    let body = std::fs::read_to_string(&md_file).unwrap();
    assert!(body.contains("new-id"), "edit should have applied: {body}");
}
/// The heading grammar is markdown-only, and this is the refusal that says so.
///
/// Added by the controller during Task 8 review: the fold introduced two new refusal
/// branches in `EditFile::call` and shipped both with no test — their error strings
/// appeared at exactly one site in the tree, the production one. That is the same shape as
/// `docs/issues/2026-09-03-markdown-grammar-librarian-guard-has-zero-test-coverage.md`,
/// filed from this very task: a branch nothing reaches is indistinguishable from a branch
/// that does not work.
///
/// Asserts on `"markdown files only"` — a phrase this refusal OWNS. `"markdown"` alone
/// would also match the librarian-guard hint and the retired `Use edit_markdown` gate, so
/// it would keep passing if this branch were deleted and a different error surfaced.
#[tokio::test]
async fn heading_grammar_on_a_non_markdown_file_is_refused() {
    let (dir, ctx) = project_ctx().await;
    let rs_file = dir.path().join("m.rs");
    std::fs::write(&rs_file, "fn a() {}\n").unwrap();

    let err = EditFile
        .call(
            json!({
                "path": rs_file.to_str().unwrap(),
                "heading": "## A",
                "action": "remove",
            }),
            &ctx,
        )
        .await
        .expect_err("heading grammar on a .rs file must be refused, not applied");

    assert!(
        err.to_string().contains("markdown files only"),
        "the refusal must name the constraint it enforces, not merely fail: {err}"
    );
    // The file must be untouched. Without this, a refusal that fired AFTER a partial write
    // would pass the assertion above — the error is evidence about the return value, never
    // about the bytes on disk.
    assert_eq!(
        std::fs::read_to_string(&rs_file).unwrap(),
        "fn a() {}\n",
        "a refused call must not have written"
    );
}

/// One grammar per batch. `edits[]` carries two incompatible item shapes — text items
/// `{old_string, new_string}` and heading items `{heading, action}` — told apart by
/// `heading` presence.
///
/// **`heading` presence is the only sound discriminator, and this test pins that.** A
/// markdown item with `action: "edit"` legitimately carries `old_string`/`new_string` too,
/// so a predicate keyed on `old_string` would classify a valid heading item as a text item
/// and route the batch to the raw path — silently, since both shapes deserialize.
#[tokio::test]
async fn edit_file_refuses_a_batch_that_mixes_the_two_grammars() {
    let (dir, ctx) = project_ctx().await;
    let md_file = dir.path().join("n.md");
    let before = "# T\n\n## A\nx\n";
    std::fs::write(&md_file, before).unwrap();

    let err = EditFile
        .call(
            json!({
                "path": md_file.to_str().unwrap(),
                "edits": [
                    {"heading": "## A", "action": "replace", "content": "y"},
                    {"old_string": "x", "new_string": "z"}
                ],
            }),
            &ctx,
        )
        .await
        .expect_err("a batch mixing both grammars must be refused, not partly applied");

    assert!(
        err.to_string().contains("mixes"),
        "the refusal must name what is wrong with the batch: {err}"
    );
    // The atomicity claim, and the reason this refusal exists rather than a best-effort
    // split: neither grammar may land. A batch that applied the heading item and then
    // refused would leave the file in a state no caller asked for.
    assert_eq!(
        std::fs::read_to_string(&md_file).unwrap(),
        before,
        "a refused mixed batch must leave the file byte-identical"
    );
}

#[tokio::test]
async fn edit_file_batch_all_replace_all_on_markdown_passes_through() {
    // Batch mode: gate must allow when every entry sets replace_all=true.
    let (dir, ctx) = project_ctx().await;
    let md_file = dir.path().join("doc.md");
    std::fs::write(&md_file, "alpha alpha bravo bravo\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": md_file.to_str().unwrap(),
                "edits": [
                    { "old_string": "alpha", "new_string": "A", "replace_all": true },
                    { "old_string": "bravo", "new_string": "B", "replace_all": true },
                ]
            }),
            &ctx,
        )
        .await;
    assert!(
        result.is_ok(),
        "edit_file batch with every replace_all=true on .md must pass through: {:?}",
        result
    );
    let body = std::fs::read_to_string(&md_file).unwrap();
    assert_eq!(body, "A A B B\n");
}

/// The librarian guard must fire on EVERY `edit_file` write path, not just the
/// one that happened to get it.
///
/// `edit_file` has three ways to reach a file — batch `edits[]`, `insert`
/// prepend/append, and a single `old_string`/`new_string` — and
/// `guard_not_librarian_managed` was called from exactly one of them. Worse, the
/// markdown gate admits three escapes and its refusal hint names all three, but
/// only `insert` landed on the guarded path. So the sequence a caller actually
/// walks — `edit_markdown` refuses (managed) -> `edit_file` refuses (markdown) ->
/// hint says `replace_all=true` -> unguarded write — is not an unlikely path
/// through the code. It is what the error messages compose into.
///
/// The `insert` rows already passed before this test existed. That is the point:
/// they prove the table discriminates, so a green run on the other four means
/// something. A test that only asked "does edit_file guard managed artifacts?"
/// had one answer for three code paths, which is how this survived.
/// docs/issues/archive/2026-08-16-edit-file-replace-all-bypasses-the-librarian-guard.md
#[tokio::test]
async fn librarian_guard_fires_on_every_edit_file_write_path() {
    // Identical apart from the `entry_prefix:` line the guard keys on. A ledger is the one
    // managed shape; a stamped `id:` alone is not refused.
    const MANAGED: &str = "---\nentry_prefix: T\nkind: tracker\n---\n\n# T\n\nalpha alpha\n";
    const PLAIN: &str = "---\nkind: notes\n---\n\n# T\n\nalpha alpha\n";

    // Every shape the .md gate admits (src/tools/edit_file/mod.rs, `allowed`).
    let paths: Vec<(&str, serde_json::Value)> = vec![
        (
            "single + replace_all",
            json!({"old_string": "alpha", "new_string": "beta", "replace_all": true}),
        ),
        (
            "batch + all replace_all",
            json!({"edits": [{"old_string": "alpha", "new_string": "beta", "replace_all": true}]}),
        ),
        (
            "insert append",
            json!({"insert": "append", "new_string": "tail\n"}),
        ),
    ];

    for (label, extra) in paths {
        for (kind, body, must_refuse) in [("managed", MANAGED, true), ("plain", PLAIN, false)] {
            let (dir, ctx) = project_ctx().await;
            let md_file = dir.path().join("doc.md");
            std::fs::write(&md_file, body).unwrap();

            let mut args = extra.clone();
            args["path"] = json!(md_file.to_str().unwrap());
            let result = EditFile.call(args, &ctx).await;

            if must_refuse {
                let err = result.expect_err(&format!(
                    "{label} on a {kind} artifact must be refused — it writes past the catalog, \
                     so no field_patch event, no shrink guard, and a stale updated_at"
                ));
                assert!(
                    err.to_string().contains("librarian-managed artifact"),
                    "{label}/{kind}: wrong error, got: {err}"
                );
                assert_eq!(
                    std::fs::read_to_string(&md_file).unwrap(),
                    body,
                    "{label}/{kind}: a refused write must leave the file untouched"
                );
            } else {
                assert!(
                    result.is_ok(),
                    "{label} on a {kind} file must still work: {result:?}"
                );
            }
        }
    }
}

/// The markdown-grammar write route's librarian guard, which had ZERO coverage anywhere
/// in the workspace.
///
/// `guard_not_librarian_managed` is reached from two `edit_file` write routes. The sibling
/// above covers only the raw-text one. Measured 2026-09-02: deleting the guard call at the
/// markdown-grammar site (`src/tools/markdown/edit_markdown.rs`) reds **nothing** across
/// both lanes, while the identical deletion at the raw-text site reds immediately. Two call
/// sites of one law, one of them unguarded — which is `IC-14` and the reason
/// "mutate once per guarded SITE, not once per feature" is a rule.
/// `docs/issues/2026-09-03-markdown-grammar-librarian-guard-has-zero-test-coverage.md`
///
/// Both sites pass `Access::Write`. The guard refuses a declared `entry_prefix` on every
/// write shape (a heading edit, a batch), so the table's refusing rows
/// are ledgers, and a stamped `id:` is a control that must pass on each shape.
///
/// **The `stamped` rows are the discriminators**: delete them and what remains is satisfied
/// by a guard that also refuses a stamped `id:` (the `plain` rows pass it, the `ledger` rows refuse). They are the only rows that tell a guard keyed on
/// `entry_prefix` from one that also reads the stamp.
///
/// The `assert_ne!` on the allowed rows is not decoration: without it an allowed row is
/// satisfied by a write that silently did nothing, so the row would keep passing if the
/// route stopped applying edits at all.
#[tokio::test]
async fn librarian_guard_fires_on_the_markdown_grammar_write_route() {
    // `id:` alone is STAMPED and is not refused. `entry_prefix:` alone is a LEDGER — it carries no id,
    // because the catalog derives one from the path. Neither key is PLAIN.
    const STAMPED: &str = "---\nid: abc513d3ee0f0b50\nkind: tracker\n---\n\n## S\n\nalpha\n";
    const LEDGER: &str = "---\nentry_prefix: T\nkind: tracker\n---\n\n## S\n\nalpha\n";
    const PLAIN: &str = "---\nkind: notes\n---\n\n## S\n\nalpha\n";

    // Every shape that routes into the heading grammar (`heading_grammar`, edit_file/mod.rs),
    // chosen so the table spans a body edit and a batch.
    let heading_edit = json!({"heading": "## S", "action": "edit",
                              "old_string": "alpha", "new_string": "beta"});
    let batch_edit = json!({"edits": [{"heading": "## S", "action": "edit",
                                       "old_string": "alpha", "new_string": "beta"}]});

    let cases: Vec<(&str, serde_json::Value, &str, &str, bool)> = vec![
        // A ledger refuses every access, body writes included: its PREFIX-N counter is
        // server-allocated, so no direct write to it is safe.
        ("heading edit", heading_edit.clone(), "ledger", LEDGER, true),
        ("batch edits[]", batch_edit.clone(), "ledger", LEDGER, true),
        // A stamped `id:` alone is not a refusal reason, for any access: the guard keeps a
        // declared `entry_prefix` only. A body edit on a merely-stamped file is ALLOWED.
        (
            "heading edit",
            heading_edit.clone(),
            "stamped",
            STAMPED,
            false,
        ),
        (
            "batch edits[]",
            batch_edit.clone(),
            "stamped",
            STAMPED,
            false,
        ),
        // Controls: nothing about a plain markdown file is guarded, either access.
        ("heading edit", heading_edit.clone(), "plain", PLAIN, false),
    ];

    // Failures are ACCUMULATED, not asserted per row, and that is load-bearing rather than
    // stylistic. A per-row `assert!` panics on the first bad row and every later row goes
    // unrun — so a mutation that breaks all four refusing rows is indistinguishable from
    // one that breaks only the first, and three rows could rot indefinitely behind a
    // neighbour that happens to fail first. Measured 2026-09-03: deleting the guard call
    // reds all four refusing rows, and the per-row form reported exactly one of them.
    let mut failures: Vec<String> = Vec::new();

    for (label, extra, kind, body, must_refuse) in cases {
        let (dir, ctx) = project_ctx().await;
        let md_file = dir.path().join("doc.md");
        std::fs::write(&md_file, body).unwrap();

        let mut args = extra.clone();
        args["path"] = json!(md_file.to_str().unwrap());
        let result = EditFile.call(args, &ctx).await;
        let after = std::fs::read_to_string(&md_file).unwrap();

        match (must_refuse, result) {
            (true, Ok(v)) => failures.push(format!(
                "{label}/{kind}: expected a refusal, got Ok({v}) — this write went past the \
                 catalog, so no field_patch event, no shrink guard, stale updated_at"
            )),
            (true, Err(e)) => {
                if !e.to_string().contains("librarian-managed artifact") {
                    failures.push(format!("{label}/{kind}: refused for the wrong reason: {e}"));
                }
                if after != body {
                    failures.push(format!(
                        "{label}/{kind}: refused, but the file changed — a refusal must be \
                         byte-identical, or the guard ran too late to protect anything"
                    ));
                }
            }
            (false, Err(e)) => failures.push(format!(
                "{label}/{kind}: expected pass-through, got Err({e}) — refusing this would \
                 restore the blanket guard the 2026-09-01 narrowing removed"
            )),
            (false, Ok(_)) => {
                if after == body {
                    failures.push(format!(
                        "{label}/{kind}: allowed, but the file is unchanged — a route that \
                         silently applied nothing would satisfy this row otherwise"
                    ));
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "{} row(s) of the markdown-grammar guard table are wrong:\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
}

#[tokio::test]
async fn edit_file_batch_mixed_replace_all_on_markdown_no_longer_gated() {
    // Since Task 8, batch text edits on .md are no longer gated on replace_all at
    // all — only heading-addressed items trip the redirect. This is the negation
    // of the old gate this test used to assert.
    let (dir, ctx) = project_ctx().await;
    let md_file = dir.path().join("doc.md");
    std::fs::write(&md_file, "alpha bravo\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": md_file.to_str().unwrap(),
                "edits": [
                    { "old_string": "alpha", "new_string": "A", "replace_all": true },
                    { "old_string": "bravo", "new_string": "B" },
                ]
            }),
            &ctx,
        )
        .await;
    assert!(
        result.is_ok(),
        "edit_file mixed batch (some replace_all=false) on .md should no longer be gated: {:?}",
        result
    );
    let body = std::fs::read_to_string(&md_file).unwrap();
    assert_eq!(body, "A B\n");
}

#[tokio::test]
async fn read_file_allows_unknown_extensions() {
    let (dir, ctx) = project_ctx().await;
    let csv_file = dir.path().join("data.csv");
    std::fs::write(&csv_file, "a,b,c\n1,2,3\n").unwrap();

    let result = ReadFile
        .call(json!({ "path": csv_file.to_str().unwrap() }), &ctx)
        .await;
    assert!(result.is_ok(), "read_file should allow unknown extensions");
}

// ── ReadFile buffering ────────────────────────────────────────────────────

#[tokio::test]
async fn read_file_small_file_returns_content_directly() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("small.txt");
    std::fs::write(&path, "# Hello\nWorld\n").unwrap();
    let result = ReadFile
        .call(json!({"file_path": path.to_str().unwrap()}), &ctx)
        .await
        .unwrap();
    assert!(
        result.get("file_id").is_none(),
        "small file should not buffer"
    );
    assert!(result["content"].as_str().unwrap().contains("Hello"));
}

#[tokio::test]
async fn read_file_small_source_file_has_hint() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("small.rs");
    std::fs::write(&path, "fn main() {}\n").unwrap();

    let result = ReadFile
        .call(json!({ "path": path.to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    let hint = result["hint"]
        .as_str()
        .expect("hint field missing for source file");
    assert!(hint.contains("symbols(path)"), "got: {hint}");
    assert!(hint.contains("include_body=true"), "got: {hint}");
}

#[tokio::test]
async fn read_file_small_non_source_file_no_hint() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("config.json");
    std::fs::write(&path, "{\"key\": \"value\"}\n").unwrap();

    let result = ReadFile
        .call(json!({ "path": path.to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    assert!(
        result.get("hint").is_none(),
        "non-source file should not have hint"
    );
}

#[tokio::test]
async fn read_file_large_file_returns_buffer_ref() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("big.txt");
    let content: String = (1..=210)
        .map(|i| format!("line {:04} {}\n", i, "x".repeat(45)))
        .collect();
    std::fs::write(&path, &content).unwrap();
    let result = ReadFile
        .call(json!({"file_path": path.to_str().unwrap()}), &ctx)
        .await
        .unwrap();
    let file_id = result["file_id"]
        .as_str()
        .expect("large file should have file_id");
    assert!(
        file_id.starts_with("@file_"),
        "file_id should start with @file_, got: {file_id}"
    );
    assert!(result["hint"].is_null(), "hint field should be absent");
    let entry = ctx.output_buffer.get(file_id).unwrap();
    assert!(entry.stdout.contains("line 0100"));
}

#[tokio::test]
async fn read_file_explicit_range_always_returns_directly() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("big.rs");
    let content: String = (1..=300).map(|i| format!("// line {}\n", i)).collect();
    std::fs::write(&path, &content).unwrap();
    let result = ReadFile
        .call(
            json!({"file_path": path.to_str().unwrap(), "start_line": 1, "end_line": 5}),
            &ctx,
        )
        .await
        .unwrap();
    assert!(
        result.get("file_id").is_none(),
        "explicit range should never buffer"
    );
    assert!(result["content"].as_str().unwrap().contains("line 1"));
}

#[tokio::test]
async fn read_file_large_explicit_range_buffers_as_file_ref() {
    // Regression test for BUG-025 (explicit-range path): when a line range
    // extracts content > TOOL_OUTPUT_BUFFER_THRESHOLD, read_file must store it as
    // a @file_* ref rather than returning {"content": "..."} inline.
    // Without the fix, call_content wraps the large JSON in a 3-line @tool_*
    // envelope, making subsequent start_line/end_line navigation return empty content.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("big.txt");
    // 300 lines × ~40 chars ≈ 12 KB — above MAX_INLINE_TOKENS threshold (10 KB)
    let content: String = (1..=300)
        .map(|i| format!("line {:04} padding_padding_padding_padd\n", i))
        .collect();
    assert!(
        content.len() > crate::tools::TOOL_OUTPUT_BUFFER_THRESHOLD,
        "test data must exceed threshold ({} bytes), got {}",
        crate::tools::TOOL_OUTPUT_BUFFER_THRESHOLD,
        content.len()
    );
    std::fs::write(&path, &content).unwrap();

    let result = ReadFile
        .call(
            json!({"file_path": path.to_str().unwrap(), "start_line": 1, "end_line": 300}),
            &ctx,
        )
        .await
        .unwrap();

    // Large range: must auto-chunk — return first chunk inline plus navigation metadata
    assert!(
        result.get("content").is_some(),
        "large explicit range should auto-chunk content inline; got: {}",
        result
    );
    assert!(
        result.get("file_id").is_some(),
        "large explicit range should buffer as @file_* for navigation; got: {}",
        result
    );
    assert!(
        !result["complete"].as_bool().unwrap_or(true),
        "large explicit range should be incomplete (more chunks follow); got: {}",
        result
    );
    assert!(
        result["next"]
            .as_str()
            .unwrap_or("")
            .contains("start_line="),
        "auto-chunked range must include a next continuation command; got: {}",
        result
    );

    // Verify the @file_* ref is navigable by sub-range
    let file_id = result["file_id"].as_str().unwrap().to_string();
    let sub = ReadFile
        .call(
            json!({"path": file_id, "start_line": 10, "end_line": 10}),
            &ctx,
        )
        .await
        .unwrap();
    assert!(
        sub["content"].as_str().unwrap_or("").contains("line 0010"),
        "sub-range on @file_* ref should return line 10; got: {}",
        sub
    );
}

#[tokio::test]
async fn read_file_small_source_file_no_longer_errors() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("lib.rs");
    let content: String = (0..105)
        .map(|i| format!("fn fn_{}() {{}}\n\n", i))
        .collect();
    std::fs::write(&path, &content).unwrap();
    let result = ReadFile
        .call(json!({"file_path": path.to_str().unwrap()}), &ctx)
        .await
        .unwrap();
    assert!(
        result.get("file_id").is_some() || result.get("content").is_some(),
        "should buffer or return content, not error; got: {}",
        result
    );
}

// ── search_pattern: regex and string pattern tests ────────────────────────

#[tokio::test]
async fn search_pattern_regex_character_class_matches() {
    // Regression: `const [a-zA-Z]+ = async` was returning 0 matches even
    // when content matched. Verify character classes + quantifiers work.
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    std::fs::write(
        dir.path().join("code.js"),
        "const foo = async () => {};\nconst bar = async () => {};\nfunction baz() {}\n",
    )
    .unwrap();

    let result = Grep
        .call(
            json!({ "pattern": "const [a-zA-Z]+ = async", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();

    let matches = flat_matches(&result);
    assert_eq!(
        matches.len(),
        2,
        "should match both const async arrow functions"
    );
    assert!(matches[0]["content"]
        .as_str()
        .unwrap()
        .contains("const foo"));
    assert!(matches[1]["content"]
        .as_str()
        .unwrap()
        .contains("const bar"));
    assert_eq!(result["total"], 2);
}

#[tokio::test]
async fn search_pattern_escaped_paren_matches_literal_paren() {
    // `if \(name === '` should match a literal `if (name === '` in source.
    // Without the backslash, `(` would open an unclosed regex group (invalid).
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    std::fs::write(
        dir.path().join("api.js"),
        "function check() {\n  if (name === 'admin') { return true; }\n}\n",
    )
    .unwrap();

    let result = Grep
        .call(
            json!({ "pattern": r"if \(name === '", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();

    let matches = flat_matches(&result);
    assert_eq!(matches.len(), 1, "escaped paren should match literal (");
    assert!(matches[0]["content"].as_str().unwrap().contains("if (name"));
}

#[tokio::test]
async fn search_pattern_unescaped_paren_literal_fallback() {
    // `if (name === '` — unescaped `(` makes invalid regex, but the input
    // doesn't look like intended regex, so it falls back to literal search.
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    std::fs::write(
        dir.path().join("api.js"),
        "function check() {\n  if (name === 'admin') { return true; }\n}\n",
    )
    .unwrap();

    let result = Grep
        .call(
            json!({ "pattern": "if (name === '", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(
        result["mode"].as_str().unwrap(),
        "literal_fallback",
        "non-regex-looking invalid regex should use literal fallback"
    );
    assert!(
        !flat_matches(&result).is_empty(),
        "literal fallback should find the text"
    );
}

#[tokio::test]
async fn search_pattern_dot_matches_any_char_not_literal_dot() {
    // `.` in a regex matches ANY character, not just a literal `.`
    // This confirms the tool is regex-based, not literal-string-based.
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    std::fs::write(
        dir.path().join("code.rs"),
        "fn main() {}\nfn_main_alt() {}\n",
    )
    .unwrap();

    let result = Grep
        .call(
            json!({ "pattern": "fn.main", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();

    // `.` matches `_` in `fn_main_alt` AND ` ` in `fn main()` — both lines match
    let matches = flat_matches(&result);
    assert_eq!(
        matches.len(),
        2,
        "dot should match any char including space and underscore"
    );
}

#[tokio::test]
async fn search_pattern_literal_fallback_on_plain_text() {
    // `if (x > 0` — unclosed `(` makes invalid regex, but no closing `)` means
    // is_regex_like returns false, so the tool falls back to literal search.
    let (dir, ctx) = project_ctx().await;
    std::fs::write(
        dir.path().join("test.rs"),
        "fn check(x: i32) -> bool { if (x > 0) { true } else { false } }\n",
    )
    .unwrap();
    let result = Grep
        .call(json!({"pattern": "if (x > 0"}), &ctx)
        .await
        .unwrap();
    assert_eq!(result["mode"].as_str().unwrap(), "literal_fallback");
    assert!(result["reason"].as_str().unwrap().contains("literal"));
    assert!(!flat_matches(&result).is_empty());
}

#[tokio::test]
async fn search_pattern_literal_fallback_zero_matches() {
    // Same fallback trigger (`if (x > 0`) but the file has no matching text,
    // so the result should be empty with mode=literal_fallback and total=0.
    let (dir, ctx) = project_ctx().await;
    std::fs::write(dir.path().join("test.rs"), "fn main() {}\n").unwrap();
    let result = Grep
        .call(json!({"pattern": "if (x > 0"}), &ctx)
        .await
        .unwrap();
    assert_eq!(result["mode"].as_str().unwrap(), "literal_fallback");
    assert!(flat_matches(&result).is_empty());
    assert_eq!(result["total"].as_u64().unwrap(), 0);
}

/// The compact header must say why the pattern was searched as text. The JSON carries a
/// `reason`; the one-line render dropped it, so the caller saw "[literal fallback]" and had to
/// guess. Albert's finding A-015.
#[tokio::test]
async fn the_literal_fallback_header_says_why() {
    let (dir, ctx) = project_ctx().await;
    std::fs::write(dir.path().join("test.rs"), "if (x > 0\n").unwrap();
    let result = Grep
        .call(json!({"pattern": "if (x > 0"}), &ctx)
        .await
        .unwrap();
    let text = Grep.format_compact(&result).unwrap();
    assert!(text.starts_with("[literal fallback]"), "got: {text}");
    assert!(text.contains("not valid regex"), "got: {text}");
}

/// Patterns are matched one line at a time, so a pattern that holds a newline can never
/// match. It used to answer a bare "0 matches". Albert's finding A-015.
#[tokio::test]
async fn a_pattern_holding_a_newline_is_refused_because_lines_match_one_at_a_time() {
    let (dir, ctx) = project_ctx().await;
    std::fs::write(dir.path().join("test.rs"), "fn a() {\n    x\n}\n").unwrap();
    let err = Grep
        .call(json!({"pattern": "fn a() {\n    x"}), &ctx)
        .await
        .expect_err("a pattern with a newline can never match line by line");
    let said = err.to_string();
    assert!(said.contains("newline"), "got: {said}");
    assert!(said.contains("one line at a time"), "got: {said}");
}

#[tokio::test]
async fn search_pattern_keeps_error_for_broken_regex_intent() {
    let (dir, ctx) = project_ctx().await;
    std::fs::write(dir.path().join("test.rs"), "fn main() {}\n").unwrap();
    // "(foo|bar" has unclosed group AND contains alternation — is_regex_like returns true
    let err = Grep
        .call(json!({"pattern": "(foo|bar"}), &ctx)
        .await
        .unwrap_err();
    assert!(
        err.downcast_ref::<RecoverableError>().is_some(),
        "broken regex with regex intent should be RecoverableError, got: {}",
        err
    );
}

#[tokio::test]
async fn search_pattern_valid_regex_has_no_mode() {
    let (dir, ctx) = project_ctx().await;
    std::fs::write(dir.path().join("test.rs"), "fn foo() {}\nfn bar() {}\n").unwrap();
    let result = Grep
        .call(json!({"pattern": r"fn \w+"}), &ctx)
        .await
        .unwrap();
    assert!(result.get("mode").is_none());
}

#[tokio::test]
async fn search_pattern_multi_file_returns_all_matches() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("a.rs"), "pub fn handler() {}\n").unwrap();
    std::fs::write(dir.path().join("b.rs"), "pub fn handler() {}\n").unwrap();
    std::fs::write(dir.path().join("c.rs"), "fn unrelated() {}\n").unwrap();

    let result = Grep
        .call(
            json!({ "pattern": "pub fn handler", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();

    let matches = flat_matches(&result);
    assert_eq!(
        matches.len(),
        2,
        "should find matches across multiple files"
    );
    let files: Vec<&str> = matches
        .iter()
        .map(|m| m["file"].as_str().unwrap())
        .collect();
    assert!(files.iter().any(|f| f.ends_with("a.rs")));
    assert!(files.iter().any(|f| f.ends_with("b.rs")));
}

#[tokio::test]
async fn search_pattern_case_sensitive_by_default() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    std::fs::write(
        dir.path().join("code.rs"),
        "async fn handler() {}\nAsync fn Handler() {}\n",
    )
    .unwrap();

    let result = Grep
        .call(
            json!({ "pattern": "async fn handler", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();

    let matches = flat_matches(&result);
    assert_eq!(
        matches.len(),
        1,
        "search should be case-sensitive by default"
    );
    assert!(matches[0]["content"].as_str().unwrap().starts_with("async"));
}

#[tokio::test]
async fn read_file_source_with_range_allowed() {
    let (dir, ctx) = project_ctx().await;
    let rs_file = dir.path().join("lib.rs");
    std::fs::write(&rs_file, "line1\nline2\nline3\nline4\nline5\n").unwrap();

    let result = ReadFile
        .call(
            json!({
                "path": rs_file.to_str().unwrap(),
                "start_line": 2,
                "end_line": 4
            }),
            &ctx,
        )
        .await
        .unwrap();

    let content = result["content"].as_str().unwrap();
    assert!(content.contains("line2"), "should include line2: {content}");
    assert!(content.contains("line4"), "should include line4: {content}");
    assert!(
        !content.contains("line5"),
        "should not include line5: {content}"
    );
}

#[tokio::test]
async fn read_file_source_without_range_now_works() {
    // Source files are no longer blocked — small ones return content directly,
    // large ones are buffered. Renamed from read_file_source_without_range_still_blocked.
    let (dir, ctx) = project_ctx().await;
    let rs_file = dir.path().join("lib.rs");
    std::fs::write(&rs_file, "fn main() {}\n").unwrap();

    let result = ReadFile
        .call(json!({ "path": rs_file.to_str().unwrap() }), &ctx)
        .await;

    assert!(
        result.is_ok(),
        "source files should now be readable: {:?}",
        result.err()
    );
    assert!(
        result.unwrap()["content"]
            .as_str()
            .unwrap()
            .contains("fn main"),
        "content should contain source"
    );
}

#[tokio::test]
async fn search_pattern_context_lines_zero_backward_compat() {
    // context_lines absent → new grouped shape (file_groups + line + content keys)
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("code.rs"), "fn main() {}\nlet x = 42;\n").unwrap();

    let result = Grep
        .call(
            json!({ "pattern": "fn main", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();

    let matches = flat_matches(&result);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0]["line"], 1);
    assert!(matches[0]["content"].as_str().unwrap().contains("fn main"));
}

#[tokio::test]
async fn search_pattern_context_lines_single_match() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    // TARGET is line 3; context=2 → block covers lines 1-5
    std::fs::write(
        dir.path().join("code.rs"),
        "line1\nline2\nTARGET\nline4\nline5\n",
    )
    .unwrap();

    let result = Grep
        .call(
            json!({
                "pattern": "TARGET",
                "path": dir.path().to_str().unwrap(),
                "context_lines": 2
            }),
            &ctx,
        )
        .await
        .unwrap();

    let matches = result["matches"].as_array().unwrap();
    assert_eq!(matches.len(), 1);
    assert_eq!(
        matches[0]["match_lines"][0], 3,
        "match_lines[0] should be 1-indexed line of TARGET"
    );
    assert_eq!(
        matches[0]["start_line"], 1,
        "start_line = match(3) - context(2) = 1"
    );
    let content = matches[0]["content"].as_str().unwrap();
    assert!(
        content.contains("line1"),
        "context_before should include line1"
    );
    assert!(content.contains("TARGET"), "content should include match");
    assert!(
        content.contains("line5"),
        "context_after should include line5"
    );
}

#[tokio::test]
async fn search_pattern_context_lines_adjacent_matches_merge() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    // MATCH_A at line 3, MATCH_B at line 5; context=2 → windows overlap → one block
    std::fs::write(
        dir.path().join("code.rs"),
        "line1\nline2\nMATCH_A\nline4\nMATCH_B\nline6\nline7\n",
    )
    .unwrap();

    let result = Grep
        .call(
            json!({
                "pattern": "MATCH_",
                "path": dir.path().to_str().unwrap(),
                "context_lines": 2
            }),
            &ctx,
        )
        .await
        .unwrap();

    let matches = result["matches"].as_array().unwrap();
    assert_eq!(
        matches.len(),
        1,
        "overlapping context windows should merge into one block"
    );
    let content = matches[0]["content"].as_str().unwrap();
    assert!(
        content.contains("MATCH_A"),
        "merged block should contain first match"
    );
    assert!(
        content.contains("MATCH_B"),
        "merged block should contain second match"
    );
    assert!(
        content.contains("line7"),
        "block should extend to MATCH_B's context_after"
    );
}

#[tokio::test]
async fn search_pattern_context_mode_total_equals_block_count_not_line_count() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    // MATCH_A at line 3, MATCH_B at line 5 — only 2 lines apart, so with context_lines=2
    // their windows overlap and merge into ONE block.
    std::fs::write(
        dir.path().join("code.rs"),
        "line1\nline2\nMATCH_A\nline4\nMATCH_B\nline6\nline7\n",
    )
    .unwrap();
    let path = dir.path().to_str().unwrap();

    // Baseline: without context_lines, total equals the raw number of matching lines (2).
    let no_ctx = Grep
        .call(json!({ "pattern": "MATCH_", "path": path }), &ctx)
        .await
        .unwrap();
    assert_eq!(
        no_ctx["total"].as_u64().unwrap(),
        2,
        "without context, total must equal the number of matching lines"
    );
    assert_eq!(flat_matches(&no_ctx).len(), 2);

    // Stale (the bug): with context_lines=2 the two matches merge into 1 block,
    // but old code still set total=2 (line count) — inconsistent with matches.len()=1.
    // Fixed: total now equals the number of merged blocks returned.
    let with_ctx = Grep
        .call(
            json!({ "pattern": "MATCH_", "path": path, "context_lines": 2 }),
            &ctx,
        )
        .await
        .unwrap();
    let matches = with_ctx["matches"].as_array().unwrap();
    let total = with_ctx["total"].as_u64().unwrap();

    // Sandwich assertion: the two matches must have merged into exactly one block
    assert_eq!(
        matches.len(),
        1,
        "adjacent matches with context_lines=2 must merge into one block"
    );
    // Fresh: total now tracks blocks, not lines — so it equals 1, not 2
    assert_eq!(
        total, 1,
        "total must be block count (1), not line count (2)"
    );
    assert_eq!(
        total,
        matches.len() as u64,
        "total must always equal matches.len()"
    );
}

#[tokio::test]
async fn search_pattern_context_lines_non_adjacent_matches_separate() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    // MATCH at line 2 and line 18; with context=2 the windows don't overlap → two blocks
    let file_content = (1..=20)
        .map(|i| {
            if i == 2 || i == 18 {
                format!("MATCH line{i}")
            } else {
                format!("other line{i}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    std::fs::write(dir.path().join("code.rs"), file_content).unwrap();

    let result = Grep
        .call(
            json!({
                "pattern": "MATCH",
                "path": dir.path().to_str().unwrap(),
                "context_lines": 2
            }),
            &ctx,
        )
        .await
        .unwrap();

    let matches = result["matches"].as_array().unwrap();
    assert_eq!(
        matches.len(),
        2,
        "non-overlapping windows should produce two separate blocks"
    );
    assert_eq!(matches[0]["match_lines"][0], 2);
    assert_eq!(matches[1]["match_lines"][0], 18);
}

#[tokio::test]
async fn search_pattern_context_lines_limit_is_global_not_per_file() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    // Each file has 2 non-adjacent matches (lines 1 and 6) with context_lines=1.
    // With context=1, windows are [0..=1] and [4..=5] — non-overlapping (gap of 2 lines).
    // Per-file: 2 match events → 2 separate blocks.
    // limit=3 → globally should stop after 3 match events total.
    // Before fix: per-file counter resets; file a emits 2 blocks, file b emits 2 blocks = 4 total.
    // After fix: counter is global; file a emits 2 blocks (count=2), file b emits 1 block (count=3, cap hit) = 3 total.
    let content = "MATCH\nother\nother\nother\nother\nMATCH\n";
    std::fs::write(dir.path().join("a.txt"), content).unwrap();
    std::fs::write(dir.path().join("b.txt"), content).unwrap();

    let result = Grep
        .call(
            json!({
                "pattern": "MATCH",
                "path": dir.path().to_str().unwrap(),
                "context_lines": 1,
                "limit": 3
            }),
            &ctx,
        )
        .await
        .unwrap();

    let matches = result["matches"].as_array().unwrap();
    let total_blocks = matches.len();
    // File a: 2 non-adjacent blocks (2 match events)
    // File b: only 1 more event before hitting max=3 → 1 block
    assert_eq!(
        total_blocks, 3,
        "limit=3 should produce exactly 3 blocks globally, got {total_blocks}"
    );
    // total reports actual match count, not block count
    assert_eq!(result["total"], 3);
    // overflow should be present since cap was hit
    assert!(
        result.get("overflow").is_some(),
        "overflow should be present when cap is hit"
    );
}

#[tokio::test]
async fn search_pattern_accepts_library_path() {
    use crate::library::registry::{DiscoveryMethod, LibraryRegistry};

    // Create a project dir and a separate library dir.
    let proj_dir = tempdir().unwrap();
    let lib_dir = tempdir().unwrap();

    // Write a file inside the library that contains a recognisable symbol.
    std::fs::write(lib_dir.path().join("lib.rs"), "pub fn hello_world() {}").unwrap();

    // Seed .codescout/libraries.json so the Agent loads the library on startup.
    std::fs::create_dir_all(proj_dir.path().join(".codescout")).unwrap();
    let mut registry = LibraryRegistry::new();
    registry.register(
        "fake-lib".to_string(),
        lib_dir.path().to_path_buf(),
        "rust".to_string(),
        DiscoveryMethod::Manual,
        true,
    );
    let registry_path = proj_dir.path().join(".codescout/libraries.json");
    registry.save(&registry_path).unwrap();

    let agent = Agent::new(Some(proj_dir.path().to_path_buf()))
        .await
        .unwrap();
    let ctx = ToolContext {
        agent,
        lsp: crate::lsp::LspManager::new_arc(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // search_pattern with a path pointing into the library — the walker must
    // start from the library root, not the project root.
    let result = Grep
        .call(
            json!({
                "pattern": "hello_world",
                "path": lib_dir.path().to_str().unwrap()
            }),
            &ctx,
        )
        .await
        .unwrap();

    let matches = flat_matches(&result);
    assert_eq!(
        matches.len(),
        1,
        "expected 1 match in library, got {matches:?}"
    );
    assert!(
        matches[0]["content"]
            .as_str()
            .unwrap()
            .contains("hello_world"),
        "match content should include the searched symbol"
    );
}

// ── ReadFile — multi-heading (headings param) ─────────────────────────────

// ── EditFile ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn edit_file_replaces_unique_match() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "hello world\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "old_string": "hello",
                "new_string": "goodbye"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok");
    let content = std::fs::read_to_string(&file).unwrap();
    assert_eq!(content, "goodbye world\n");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn stock_observer_pins_actual_edit_file_write() {
    use crate::observations::server::{observe_call, LocalInvocationId, ObservationContext};
    use crate::observations::store::{enable, read_store, Limits};
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "hello world\n").unwrap();
    git2::Repository::init(dir.path()).unwrap();
    enable(dir.path()).unwrap();
    let meta =
        json!({"sessionId":"writer-root","threadId":"writer-child","callId":"edit_file-call"});
    let context = ObservationContext::from_meta(
        Some(dir.path().to_path_buf()),
        meta.as_object(),
        Some(&crate::tools::ClientIdentity {
            name: "codex-mcp-client".into(),
            version: Some("0.167.0".into()),
        }),
    );
    let arguments =
        json!({"path":file.to_str().unwrap(),"old_string":"hello","new_string":"goodbye"});
    observe_call(
        context,
        LocalInvocationId::new("real-tool-connection", 0),
        "edit_file",
        &arguments,
        async {
            EditFile
                .call_content(arguments.clone(), &ctx)
                .await
                .map(rmcp::model::CallToolResult::success)
                .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))
        },
    )
    .await
    .unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "goodbye world\n");
    let read = read_store(dir.path(), Limits::default());
    assert!(read.diagnostics.is_empty(), "{:?}", read.diagnostics);
    let committed: Vec<_> = read
        .records
        .iter()
        .flat_map(|r| r.targets.iter().map(move |t| (r, t)))
        .filter(|(_, t)| t.phase == "committed")
        .collect();
    assert_eq!(committed.len(), 1);
    assert_eq!(
        committed[0].0.caller.principal.as_deref(),
        Some("codex:writer-root")
    );
    assert_eq!(
        committed[0].0.caller.thread_id.as_deref(),
        Some("writer-child")
    );
    assert_eq!(
        committed[0].1.path,
        file.canonicalize().unwrap().to_str().unwrap()
    );
    assert_eq!(
        committed[0].1.fingerprint.as_ref().unwrap(),
        &crate::observations::contract::bytes_fingerprint(std::fs::read(&file).unwrap().as_slice())
    );
}

#[tokio::test]
async fn edit_file_empty_new_string_deletes() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "aaa bbb ccc\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "old_string": " bbb",
                "new_string": ""
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok");
    let content = std::fs::read_to_string(&file).unwrap();
    assert_eq!(content, "aaa ccc\n");
}

#[tokio::test]
async fn edit_file_not_found_errors() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "hello world\n").unwrap();

    let err = EditFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "old_string": "does not exist",
                "new_string": "replacement"
            }),
            &ctx,
        )
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("not found"),
        "error should mention 'not found', got: {msg}"
    );
}

#[tokio::test]
async fn edit_file_multiple_matches_without_replace_all_errors() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "foo bar foo baz foo\n").unwrap();

    let err = EditFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "old_string": "foo",
                "new_string": "qux"
            }),
            &ctx,
        )
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("3 times"),
        "error should mention '3 times', got: {msg}"
    );
    // File must be untouched
    let content = std::fs::read_to_string(&file).unwrap();
    assert_eq!(content, "foo bar foo baz foo\n");
}

#[tokio::test]
async fn edit_file_replace_all_replaces_all_occurrences() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "foo bar foo baz foo\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "old_string": "foo",
                "new_string": "qux",
                "replace_all": true
            }),
            &ctx,
        )
        .await
        .unwrap();

    // The count of replaced sites is reported, so a caller who meant two sites sees three
    // (docs/issues/2026-11-02-edit-file-replace-all-answers-a-bare-ok-…, U-37/U-38).
    assert_eq!(result["status"], "ok");
    assert_eq!(result["replaced"], json!(3));
    let content = std::fs::read_to_string(&file).unwrap();
    assert_eq!(content, "qux bar qux baz qux\n");
}

#[tokio::test]
async fn edit_file_replace_all_reports_one_when_one_site_matched() {
    // U-38 shape: the caller meant two sites, only one matched. The answer must show 1.
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "alpha\n    alpha_other\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "old_string": "alpha\n",
                "new_string": "omega\n",
                "replace_all": true
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok");
    assert_eq!(result["replaced"], json!(1));
}

#[tokio::test]
async fn edit_file_without_replace_all_answers_no_replaced_count() {
    // The common single-site call stays short: the count is always 1 there.
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "foo bar\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "old_string": "foo",
                "new_string": "qux"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok");
    assert!(
        result.get("replaced").is_none(),
        "the count belongs to replace_all: {result}"
    );
}

#[tokio::test]
async fn edit_file_batch_reports_the_count_of_each_edit_when_one_uses_replace_all() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "foo foo foo bar\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "edits": [
                    {"old_string": "foo", "new_string": "qux", "replace_all": true},
                    {"old_string": "bar", "new_string": "baz"}
                ]
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok");
    assert_eq!(result["replaced"], json!([3, 1]));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "qux qux qux baz\n");
}

#[tokio::test]
async fn edit_file_batch_without_replace_all_answers_no_replaced_count() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "foo bar\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "edits": [
                    {"old_string": "foo", "new_string": "qux"},
                    {"old_string": "bar", "new_string": "baz"}
                ]
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok");
    assert!(
        result.get("replaced").is_none(),
        "the count belongs to replace_all: {result}"
    );
}
#[tokio::test]
async fn edit_file_replace_all_through_a_fallback_match_reports_the_one_window_it_rewrote() {
    // The fallback matchers (CRLF-tolerant, whitespace-normalized) rewrite one window whatever
    // `replace_all` says. A caller who meant every site must see 1 here, not a bare answer (U-38).
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "x\r\ny\r\nmid\r\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "old_string": "x\ny\n",
                "new_string": "z\n",
                "replace_all": true
            }),
            &ctx,
        )
        .await
        .unwrap();

    // Which fallback matched (CRLF-tolerant or whitespace-normalized) is not the point here;
    // both rewrite one window, and the answer must say so.
    assert!(result["applied_via"].is_string(), "{result}");
    assert_eq!(result["replaced"], json!(1), "{result}");
}

#[tokio::test]
async fn edit_file_empty_old_string_errors() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "some content\n").unwrap();

    let err = EditFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "old_string": "",
                "new_string": "replacement"
            }),
            &ctx,
        )
        .await
        .unwrap_err();

    let recoverable = err
        .downcast_ref::<RecoverableError>()
        .expect("expected a RecoverableError");
    let hint = recoverable.hint().unwrap_or("");
    assert!(
        hint.contains("create_file"),
        "expected error hint to mention create_file, got: {hint}"
    );
}

#[tokio::test]
async fn edit_file_multiline_replace() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "fn old() {\n    todo!()\n}\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "old_string": "fn old() {\n    todo!()\n}",
                "new_string": "fn new_func() {\n    42\n}"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok");
    let content = std::fs::read_to_string(&file).unwrap();
    assert_eq!(content, "fn new_func() {\n    42\n}\n");
}

#[tokio::test]
async fn edit_file_whitespace_sensitive() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "    indented\n").unwrap();

    // old_string without leading spaces still matches as a substring
    let result = EditFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "old_string": "indented",
                "new_string": "replaced"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok");
    let content = std::fs::read_to_string(&file).unwrap();
    assert_eq!(content, "    replaced\n");
}

#[tokio::test]
async fn edit_file_answers_an_object_whose_status_is_ok() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "hello world\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "old_string": "hello",
                "new_string": "goodbye"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok");
    assert!(
        result.is_object(),
        "the answer is an object that carries status, lines and checked"
    );
}

#[test]
fn tree_glob_format_compact_shows_count() {
    use serde_json::json;
    let tool = Tree;
    let result = json!({ "files": ["src/a.rs", "src/b.rs"], "total": 2 });
    let text = tool.format_compact(&result).unwrap();
    assert!(text.contains("2 files"), "got: {text}");
}
// ── EditFile: whitespace-normalized fallback ──────────────────────────────

#[tokio::test]
async fn normalized_apply_lands_and_reindents_with_note() {
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("a.rs");
    // File uses tab indentation; agent supplies space-indented old_string.
    // The space-prefixed old_string is NOT a literal substring of the tab-indented file,
    // so match_count == 0 and the normalized fallback fires.
    std::fs::write(&f, "fn a() {\n\t\tlet x = 1;\n}\n").unwrap();
    let result = EditFile
        .call(json!({ "path": f.to_str().unwrap(), "old_string": "    let x = 1;", "new_string": "    let x = 42;" }), &ctx)
        .await
        .unwrap();
    assert_eq!(result["applied_via"], "whitespace-normalized match");
    assert_eq!(
        std::fs::read_to_string(&f).unwrap(),
        "fn a() {\n\t\tlet x = 42;\n}\n"
    );
}

#[tokio::test]
async fn normalized_apply_handles_trailing_newline_in_strings() {
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("a.rs");
    // Tabs in file, spaces in old_string → no exact substring → match_count == 0 →
    // the whitespace-normalized fallback fires. old_string AND new_string end in '\n';
    // this proves the strip_suffix('\n') fix (without it the result would gain a blank line).
    std::fs::write(&f, "fn a() {\n\t\tlet x = 1;\n}\n").unwrap();
    let result = EditFile
        .call(
            json!({
                "path": f.to_str().unwrap(),
                "old_string": "    let x = 1;\n",
                "new_string": "    let x = 42;\n"
            }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(result["applied_via"], "whitespace-normalized match");
    assert_eq!(
        std::fs::read_to_string(&f).unwrap(),
        "fn a() {\n\t\tlet x = 42;\n}\n"
    );
}

#[tokio::test]
async fn exact_match_preferred_no_note() {
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("a.txt");
    std::fs::write(&f, "hello world\n").unwrap();
    let result = EditFile
        .call(
            json!({ "path": f.to_str().unwrap(), "old_string": "world", "new_string": "there" }),
            &ctx,
        )
        .await
        .unwrap();
    assert!(result.get("applied_via").is_none());
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "hello there\n");
}

#[tokio::test]
async fn normalized_ambiguous_errors_without_writing() {
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("a.txt");
    // Tabs in file, spaces in old_string → NO exact substring (match_count == 0) →
    // the normalized fallback runs and matches TWO windows → ambiguous arm → error, no write.
    let original = "\tlog()\nmid\n\t\tlog()\n";
    std::fs::write(&f, original).unwrap();
    let result = EditFile
            .call(
                json!({ "path": f.to_str().unwrap(), "old_string": "    log()", "new_string": "    trace()" }),
                &ctx,
            )
            .await;
    assert!(result.is_err(), "ambiguous normalized match must error");
    assert_eq!(
        std::fs::read_to_string(&f).unwrap(),
        original,
        "file must be untouched"
    );
}

#[tokio::test]
async fn content_diff_falls_through_to_nearest_text_error() {
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("a.txt");
    let original = "    let x = 1;\n";
    std::fs::write(&f, original).unwrap();
    let result = EditFile
        .call(json!({ "path": f.to_str().unwrap(), "old_string": "    let x = 2;", "new_string": "let x = 3;" }), &ctx)
        .await;
    assert!(result.is_err());
    assert_eq!(std::fs::read_to_string(&f).unwrap(), original);
}
#[tokio::test]
async fn normalized_fallback_disabled_for_python() {
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("g.py");
    // Tabs in file, spaces in old_string → no exact substring (match_count == 0). A
    // whitespace-normalized window WOULD match the body line, and pre-guard this applied
    // (re-indenting into the file's tabs). Python is indentation-significant, so the
    // fallback must be disabled: error, file untouched.
    let original = "def f():\n\t\tx = 1\n";
    std::fs::write(&f, original).unwrap();
    let result = EditFile
        .call(
            json!({ "path": f.to_str().unwrap(), "old_string": "    x = 1", "new_string": "    x = 42" }),
            &ctx,
        )
        .await;
    assert!(
        result.is_err(),
        "normalized fallback must be disabled for Python"
    );
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("indentation-significant"),
        "error must explain the fallback is disabled for indentation-significant languages"
    );
    assert_eq!(
        std::fs::read_to_string(&f).unwrap(),
        original,
        "file must be untouched"
    );
}

#[test]
fn find_crlf_tolerant_windows_matches_across_crlf_line_endings() {
    // The exact bug: a Windows-checked-out file has \r\n endings, but a multi-line
    // old_string arrives with bare \n (the normal MCP payload shape). A byte-exact
    // substring search never matches; this fallback must.
    let content = "def f():\r\n    x = 1\r\n    return x\r\n";
    let old = "    x = 1\n    return x";
    let w = find_crlf_tolerant_windows(content, old);
    assert_eq!(w.len(), 1);
    assert_eq!((w[0].start_line, w[0].end_line), (2, 3));
}

#[test]
fn find_crlf_tolerant_windows_does_not_tolerate_indentation_diff() {
    // Unlike find_normalized_windows, this must NOT erase leading-whitespace
    // differences -- only the trailing \r. A dedented old_string must not match.
    let content = "def f():\r\n        x = 1\r\n";
    let old = "    x = 1";
    let w = find_crlf_tolerant_windows(content, old);
    assert!(
        w.is_empty(),
        "indentation differences must not be tolerated by the CRLF-only fallback"
    );
}

#[tokio::test]
async fn edit_file_crlf_tolerant_match_succeeds_on_python_file() {
    // Companion to normalized_fallback_disabled_for_python: THAT test proves the
    // indentation-erasing fallback correctly stays off for Python. THIS test proves
    // Python isn't left with zero recovery -- a multi-line old_string that differs
    // from a CRLF file ONLY in its line-ending byte must still succeed, since no
    // indentation is at stake. Real-world trigger: core.autocrlf=true checks .py
    // files out with \r\n; an edit_file call built from LF-only text otherwise fails
    // on every multi-line anchor in the repo (confirmed 2026-07-08, Mercury BOM).
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("g.py");
    let original = "def f():\r\n    x = 1\r\n    return x\r\n";
    std::fs::write(&f, original).unwrap();
    let result = EditFile
        .call(
            json!({
                "path": f.to_str().unwrap(),
                "old_string": "    x = 1\n    return x",
                "new_string": "    x = 42\n    return x"
            }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(result["status"], "ok");
    assert_eq!(result["applied_via"], "crlf-tolerant match");
    let after = std::fs::read_to_string(&f).unwrap();
    assert_eq!(after, "def f():\r\n    x = 42\r\n    return x\r\n");
}
#[tokio::test]
async fn edit_file_crlf_tolerant_match_refuses_a_python_dedent_tree_sitter_does_not_flag() {
    // The CRLF-tolerant branch runs BEFORE the `indentation_significant` early return, so a
    // Python file reaches its `after && !before` gate — unlike the whitespace-normalized
    // gate below it, which Python never reaches. That gate asked tree-sitter only, and wrote
    // this dedent (measured on the live tool 2026-09-30: `py_compile` then failed).
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("g.py");
    let original = "def f():\r\n    return 1\r\ndef g():\r\n    return 2\r\n";
    std::fs::write(&f, original).unwrap();
    // tree-sitter-invisible post-image, asserted so the test cannot pass on the old check.
    assert!(
        !crate::ast::has_syntax_errors(
            "def f():\n    return 1\ndef g():\n    return 2\n  x = 3\n",
            "python"
        ),
        "fixture is no longer tree-sitter-invisible; pick a new one"
    );

    let err = EditFile
        .call(
            json!({
                "path": f.to_str().unwrap(),
                "old_string": "def g():\n    return 2",
                "new_string": "def g():\n    return 2\n  x = 3"
            }),
            &ctx,
        )
        .await
        .expect_err("a CRLF-tolerant rewrite that breaks Python indentation must be refused");

    assert!(
        err.to_string().contains("would introduce syntax errors"),
        "refusal should say why, got: {err}"
    );
    assert_eq!(
        std::fs::read_to_string(&f).unwrap(),
        original,
        "a refused edit writes nothing"
    );
}

#[tokio::test]
async fn normalized_fallback_disabled_for_yaml() {
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("c.yaml");
    // YAML isn't recognized by detect_language (so it never had an AST gate), yet its
    // indentation is semantic. The extension-based guard must still disable the fallback.
    let original = "root:\n\t\tkey: 1\n";
    std::fs::write(&f, original).unwrap();
    let result = EditFile
        .call(
            json!({ "path": f.to_str().unwrap(), "old_string": "    key: 1", "new_string": "    key: 42" }),
            &ctx,
        )
        .await;
    assert!(
        result.is_err(),
        "normalized fallback must be disabled for YAML"
    );
    assert_eq!(
        std::fs::read_to_string(&f).unwrap(),
        original,
        "file must be untouched"
    );
}

#[tokio::test]
async fn mid_line_miss_stays_exact_only() {
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("a.txt");
    let original = "let total = a + b + c;\n";
    std::fs::write(&f, original).unwrap();
    let result = EditFile
        .call(json!({ "path": f.to_str().unwrap(), "old_string": "a + X + c", "new_string": "a + b + d" }), &ctx)
        .await;
    assert!(result.is_err());
    assert_eq!(std::fs::read_to_string(&f).unwrap(), original);
}

#[test]
fn infer_edit_hint_remove_when_new_string_empty() {
    let hint = infer_edit_hint("fn foo() {\n    bar();\n}", "");
    assert!(hint.contains("edit_code"), "got: {hint}");
}

#[test]
fn infer_edit_hint_replace_symbol_for_rust_fn() {
    let hint = infer_edit_hint("fn foo() {\n    old();\n}", "fn foo() {\n    new();\n}");
    assert!(hint.contains("edit_code"), "got: {hint}");
}

#[test]
fn infer_edit_hint_replace_symbol_for_python_def() {
    // new_string same length or shorter → replace_symbol branch
    let hint = infer_edit_hint(
        "def process(x):\n    return x",
        "def process(x):\n    return y",
    );
    assert!(hint.contains("edit_code"), "got: {hint}");
}

#[test]
fn infer_edit_hint_replace_symbol_for_class() {
    let hint = infer_edit_hint("class Foo {\n    x: i32\n}", "class Foo {\n    y: i32\n}");
    assert!(hint.contains("edit_code"), "got: {hint}");
}
#[test]
fn find_def_keyword_ignores_class_in_comment() {
    // Regression: "class" inside a comment line must not trip the structural guard.
    // Reported friction: editing Java/Kotlin code with "slot-intersection class" in a comment
    // caused the guard to fire even though no real class definition was being rewritten.
    use super::{find_def_keyword, structural_keyword};

    // "class " appears only in a comment — must not be detected
    let s = "// handles the slot-intersection class cases\nfoo = bar;\n";
    assert!(
        find_def_keyword(s, "java").is_none(),
        "comment-only 'class' must not be a def keyword"
    );
    assert!(
        find_def_keyword(s, "kotlin").is_none(),
        "comment-only 'class' must not be a def keyword (kotlin)"
    );

    // Real class definition must still be detected
    let real = "class Foo {\n    x: i32\n}";
    assert!(find_def_keyword(real, "java").is_some());
    assert!(find_def_keyword(real, "kotlin").is_some());

    // structural_keyword must stay silent for the comment case
    let result = structural_keyword(
        "Foo.java",
        "// slot-intersection class cases\nfoo = bar;\n",
        "// slot-intersection class cases\nbaz = bar;\n",
    );
    assert!(
        result.is_none(),
        "the classifier must not fire for comment-only keyword: {result:?}"
    );
}

/// Regression: a keyword that merely appears *inside an identifier* is not a
/// definition. The keywords carry a trailing space, which supplies the right-hand
/// boundary — nothing supplied the left one, so `via_trait ` matched `trait ` and
/// `my_fn ` matched `fn `.
///
/// Not hypothetical: `let via_trait = CodeEmbedder::embed_document_one(…)` was
/// rejected as a structural rewrite while adding a test, and the only fix was to
/// rename the variable.
#[test]
fn find_def_keyword_ignores_a_keyword_inside_an_identifier() {
    assert_eq!(
        find_def_keyword(
            "        let via_trait = CodeEmbedder::embed_document_one(&emb, \"x\");",
            "rust"
        ),
        None,
        "`via_trait` is an identifier, not a trait definition"
    );
    assert_eq!(
        find_def_keyword("    let my_fn = compute();", "rust"),
        None,
        "`my_fn` is an identifier, not a fn definition"
    );
    assert_eq!(
        find_def_keyword("    let x = self.inner_impl (a);", "rust"),
        None,
        "`inner_impl ` is an identifier, not an impl block"
    );
}

/// The control for the test above: real definitions must still be caught, whether
/// at line start or behind modifiers and indentation. A word-boundary rule that
/// also stopped matching these would trade a false positive for a false negative,
/// which is the strictly worse direction for this guard.
#[test]
fn find_def_keyword_still_catches_real_definitions() {
    assert_eq!(find_def_keyword("fn foo() {", "rust"), Some("fn "));
    assert!(
        find_def_keyword("    pub async fn foo() {", "rust").is_some(),
        "a definition behind modifiers must still match"
    );
    assert!(
        find_def_keyword("impl Trait for Thing {", "rust").is_some(),
        "an impl block must still match"
    );
    assert!(
        find_def_keyword("pub trait Seam {", "rust").is_some(),
        "a trait definition must still match"
    );
    assert!(
        find_def_keyword("    class Foo:", "python").is_some(),
        "non-rust languages use the same matcher"
    );
}

/// Probe 2 of `docs/issues/archive/2026-09-11-edit-file-reads-a-keyword-in-prose-as-a-symbol-definition.md`.
/// The keyword sits in a TRAILING comment, so the line-leading filter in
/// `find_def_keyword` never reaches it and the word-boundary rule reads prose as code.
///
/// The comment marker's POSITION is the load-bearing detail on every line below: move
/// `//` or `#` to the start of the line and each of these becomes a duplicate of
/// `find_def_keyword_ignores_class_in_comment`, still green, testing nothing new.
#[test]
fn find_def_keyword_ignores_a_keyword_in_a_trailing_comment() {
    assert_eq!(
        find_def_keyword(
            "    1 // this trailing comment mentions a fn but defines nothing",
            "rust"
        ),
        None,
        "a keyword after `//` is prose, not a definition"
    );
    assert_eq!(
        find_def_keyword("    x = 1  # rename the class later", "python"),
        None,
        "python's line comment is `#`, and `//` is not one"
    );
}

/// The second residual `contains_def_keyword_at_word_start` documents and declines to
/// fix: a keyword inside a string literal matches because the preceding `"` is not a
/// word character.
///
/// The quotes are the load-bearing detail — strip them and this is a real definition
/// that MUST still be caught, which `find_def_keyword_still_catches_real_definitions`
/// asserts directly above.
#[test]
fn find_def_keyword_ignores_a_keyword_inside_a_string_literal() {
    assert_eq!(
        find_def_keyword("    assert!(s.contains(\"fn \"));", "rust"),
        None,
        "a keyword inside a string literal defines nothing"
    );
}

/// The refusal must not name a keyword the source does not contain.
///
/// `blank_non_code` blanked non-code bytes with SPACES, and every needle here carries a
/// trailing space to supply its right word boundary — so a possessive read as a string
/// opener (`class's` -> `class` + filler) satisfied `"class "`, which appears nowhere in
/// the input. A caller searching for what the refusal named found nothing, which reads
/// as a broken guard rather than as an apostrophe. `4d2e4052e1272a69`.
///
/// Asserted at the UNIT here and at the guard in
/// `guard_allows_a_possessive_in_prose_but_still_catches_a_python_definition` — the
/// 2026-09-11 fix established that a kill at one site says nothing about the other.
///
/// Mutation that must kill this: restore `' '` as the mask filler in
/// `crate::util::text`'s `scan_line_into`.
#[test]
fn find_def_keyword_does_not_fabricate_a_keyword_from_a_possessive() {
    assert_eq!(
        find_def_keyword("    each class's field is the copy", "python"),
        None,
        "`class's` contains no `class ` — the mask must not invent one"
    );
    // Opposite direction, and the reason this is a pair: a fix that simply stopped
    // scanning would satisfy the assertion above and fail this one.
    assert!(
        find_def_keyword("    class Foo:", "python").is_some(),
        "a real definition must still be caught"
    );
}

/// The same defect at the GUARD, because that is the site it was reported at and a unit
/// kill says nothing about the caller — the pairing the 2026-09-11 fix established.
///
/// The docstring is the load-bearing fixture detail, and NOT for the reason it looks.
/// Only the `"""` opener LINE is blanked; line 3 re-enters the scanner as code, so the
/// possessive on it is scanned exactly as if it were source. Move the prose onto the
/// opener line and this asserts nothing.
///
/// What this deliberately does NOT assert: a genuine `class ` in docstring prose. That
/// still refuses, because `blank_non_code` scans each line independently — it receives
/// the lines an edit CHANGED, which are not contiguous source. That residual is named
/// at the refusal site in `crate::prompts`, not narrowed here.
#[test]
fn guard_allows_a_possessive_in_prose_but_still_catches_a_python_definition() {
    use super::structural_keyword;

    let before = "\"\"\"Census probe.\n\nReads the ledger.\n\"\"\"\n\nX = 1\n";
    let prose = "\"\"\"Census probe.\n\nReads the ledger. Each class's field is the copy.\n\"\"\"\n\nX = 1\n";
    assert!(
        structural_keyword("subject.py", before, prose).is_none(),
        "a possessive in prose defines nothing — the edit must be allowed"
    );

    // Same guard, opposite direction: a real definition added in new_string.
    let smuggled =
        "\"\"\"Census probe.\n\nReads the ledger.\n\"\"\"\n\nX = 1\n\nclass Smuggled:\n    pass\n";
    assert!(
        structural_keyword("subject.py", before, smuggled).is_some(),
        "a new class definition must still refuse"
    );
}

#[test]
fn guard_allows_blank_line_before_unchanged_fn() {
    // spec 2026-06-16: inserting a blank line before an existing fn (ktlint).
    // The `fn` line is byte-identical in old and new — unchanged context.
    let old = "    let flat = HashMap::new();\n    fn covered() {}";
    let new = "    let flat = HashMap::new();\n\n    fn covered() {}";
    assert!(structural_keyword("x.rs", old, new).is_none());
}

#[test]
fn guard_allows_kotlin_blank_line_before_unchanged_fun() {
    // Exact backend-kotlin 2026-06-16 repro shape.
    let old = "    val m = HashMap<String, Int>()\n    fun covered(): Int = 0";
    let new = "    val m = HashMap<String, Int>()\n\n    fun covered(): Int = 0";
    assert!(structural_keyword("x.kt", old, new).is_none());
}

#[test]
fn guard_allows_comment_added_before_unchanged_fn() {
    let old = "let x = 1;\nfn foo() {}";
    let new = "let x = 1;\n// helper\nfn foo() {}";
    assert!(structural_keyword("x.rs", old, new).is_none());
}

/// Probes 2 and 4 of
/// `docs/issues/archive/2026-09-11-edit-file-reads-a-keyword-in-prose-as-a-symbol-definition.md`,
/// asserted at the GUARD rather than at `find_def_keyword`, because that is the site
/// the reported defect was observed at and a unit kill says nothing about the caller.
///
/// The two halves must move in opposite directions, and that is the whole point of
/// pairing them here: a "fix" that simply stopped looking for keywords would satisfy
/// the first assertion and fail the second. `smuggled_in` reaches the keyword test
/// only because `fn ` sits behind `pub `, so it is also the regression floor that
/// rejected the line-leading fix sketch.
#[test]
fn guard_reads_a_trailing_comment_as_prose_but_still_catches_a_smuggled_definition() {
    use super::structural_keyword;

    // The `//` is load-bearing: move it to the start of the line and the pre-existing
    // line-leading filter handles the case, and this asserts nothing new.
    let unchanged = "pub fn alpha() -> usize {\n    1\n}";
    let commented = "pub fn alpha() -> usize {\n    1 // this trailing comment mentions a fn but defines nothing\n}";
    assert!(
        structural_keyword("subject.rs", unchanged, commented).is_none(),
        "a keyword in a trailing comment is prose — the edit must be allowed"
    );

    // Same guard, opposite direction: an added definition behind a `pub ` modifier.
    let smuggled =
        "pub fn existing() -> usize {\n    1\n}\n\npub fn smuggled_in() -> usize {\n    2\n}";
    let existing = "pub fn existing() -> usize {\n    1\n}";
    assert!(
        structural_keyword("subject.rs", existing, smuggled).is_some(),
        "BUG-050: a new definition spliced into new_string must still refuse"
    );
}

#[test]
fn a_fn_rename_is_structural() {
    let old = "fn foo() {\n    body();\n}";
    let new = "fn bar() {\n    body();\n}";
    let keyword = structural_keyword("x.rs", old, new).expect("a renamed fn is structural");
    assert_eq!(keyword, "fn ");
}

#[test]
fn a_new_fn_introduced_in_new_string_is_structural() {
    // BUG-050: a new symbol spliced into new_string is an *added* line absent
    // from old_string -> still blocked.
    let old = "let a = 1;\nlet b = 2;";
    let new = "let a = 1;\nfn helper() {}\nlet b = 2;";
    assert!(structural_keyword("x.rs", old, new).is_some());
}

#[test]
fn a_changed_keyword_line_is_structural_despite_unchanged_keyword_context() {
    // Unchanged `fn keep` context must not mask the changed `fn foo` -> `fn bar`.
    let old = "fn keep() {}\nfn foo() {}";
    let new = "fn keep() {}\nfn bar() {}";
    let keyword = structural_keyword("x.rs", old, new).expect("a changed fn line is structural");
    assert_eq!(keyword, "fn ");
}
#[test]
fn a_pure_deletion_of_a_nonempty_module_is_structural() {
    // Deleting a symbol is a structural change like any other: it is applied, and rejected only
    // when it leaves a parse error. An exemption for `new_string.is_empty()` was tried on
    // 2026-08-15 and reverted; the classifier keeps deletions in, so the stricter write policy
    // covers them.
    let old = "mod doomed {\n    fn a() {}\n    fn b() {}\n}\n";
    assert!(structural_keyword("x.rs", old, "").is_some());
}

#[test]
fn infer_edit_hint_insert_code_when_new_is_longer() {
    let hint = infer_edit_hint("placeholder", "fn extra() {\n    todo!();\n}\nplaceholder");
    assert!(hint.contains("edit_code"), "got: {hint}");
}

#[tokio::test]
async fn edit_file_allows_singleline_on_rust_source() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "let x = 1;\n").unwrap();

    let result = EditFile
        .call(
            json!({"path": "src/lib.rs", "old_string": "x = 1", "new_string": "x = 2"}),
            &ctx,
        )
        .await;

    assert!(
        result.is_ok(),
        "single-line edits on source should pass: {:?}",
        result.err()
    );
}

#[tokio::test]
async fn edit_file_allows_multiline_on_non_source() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("README.txt");
    std::fs::write(&path, "line one\nline two\n").unwrap();

    let result = EditFile
            .call(
                json!({"path": "README.txt", "old_string": "line one\nline two", "new_string": "updated one\nupdated two"}),
                &ctx,
            )
            .await;

    assert!(
        result.is_ok(),
        "multi-line edits on non-source should pass: {:?}",
        result.err()
    );
}

#[tokio::test]
async fn edit_file_applies_a_structural_python_rename() {
    // A def rename is structural, and it parses: it is applied.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("app.py");
    std::fs::write(&path, "def greet():\n    print('hello')\n").unwrap();

    EditFile
        .call(
            json!({"path": "app.py", "old_string": "def greet():\n    print('hello')", "new_string": "def hello():\n    print('hello')"}),
            &ctx,
        )
        .await
        .expect("a structural rename on Python that parses must be applied");

    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "def hello():\n    print('hello')\n"
    );
}

#[tokio::test]
async fn edit_file_applies_a_structural_deletion() {
    // Deleting a symbol is structural, and it parses: it is applied.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "fn foo() {\n    bar();\n}\n").unwrap();

    EditFile
        .call(
            json!({"path": "src/lib.rs", "old_string": "fn foo() {\n    bar();\n}", "new_string": ""}),
            &ctx,
        )
        .await
        .expect("a structural deletion that parses must be applied");

    assert_eq!(std::fs::read_to_string(&path).unwrap(), "\n");
}

// --- IL-2: a structural edit is applied unless it introduces a parse error (2026-11-27) ---

#[tokio::test]
async fn a_structural_single_edit_that_parses_is_applied() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "fn old() {\n    1;\n}\n").unwrap();

    let result = EditFile
        .call(
            json!({"path": "src/lib.rs", "old_string": "fn old() {\n    1;\n}", "new_string": "fn renamed() {\n    2;\n}"}),
            &ctx,
        )
        .await
        .expect("a structural edit that parses must be applied");

    assert!(result.get("warning").is_none(), "got: {result}");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "fn renamed() {\n    2;\n}\n"
    );
}

#[tokio::test]
async fn a_structural_single_edit_that_breaks_the_parse_writes_nothing() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let before = "fn old() {\n    1;\n}\n";
    std::fs::write(&path, before).unwrap();

    let err = EditFile
        .call(
            json!({"path": "src/lib.rs", "old_string": "fn old() {\n    1;\n}", "new_string": "fn broken( {\n    1;\n}"}),
            &ctx,
        )
        .await
        .expect_err("a structural edit that breaks the parse must be rejected");

    let msg = err.to_string();
    assert!(
        msg.contains("left the file syntactically invalid"),
        "got: {msg}"
    );
    assert!(
        !msg.contains("contains a symbol definition"),
        "the usage classifier would count this as il2_structural_edit; got: {msg}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
}

#[tokio::test]
async fn a_structural_edit_on_a_file_that_already_failed_to_parse_is_applied() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    // The unclosed brace of `open` is the file's own error, present before the edit.
    std::fs::write(&path, "fn a() {\n    1;\n}\nfn open() {\n").unwrap();

    EditFile
        .call(
            json!({"path": "src/lib.rs", "old_string": "fn a() {\n    1;\n}", "new_string": "fn b() {\n    2;\n}"}),
            &ctx,
        )
        .await
        .expect("an error the edit did not make must not reject it");

    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "fn b() {\n    2;\n}\nfn open() {\n"
    );
}

#[tokio::test]
async fn a_structural_batch_that_parses_is_applied() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "fn a() {\n    1;\n}\nconst X: i32 = 1;\n").unwrap();

    EditFile
        .call(
            json!({"path": "src/lib.rs", "edits": [
                {"old_string": "fn a() {\n    1;\n}", "new_string": "fn b() {\n    2;\n}"},
                {"old_string": "const X: i32 = 1;", "new_string": "const X: i32 = 2;"}
            ]}),
            &ctx,
        )
        .await
        .expect("a structural batch that parses must be applied");

    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "fn b() {\n    2;\n}\nconst X: i32 = 2;\n"
    );
}

#[tokio::test]
async fn a_structural_batch_that_breaks_the_parse_writes_nothing() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let before = "fn a() {\n    1;\n}\nconst X: i32 = 1;\n";
    std::fs::write(&path, before).unwrap();

    let err = EditFile
        .call(
            json!({"path": "src/lib.rs", "edits": [
                {"old_string": "fn a() {\n    1;\n}", "new_string": "fn b( {\n    2;\n}"},
                {"old_string": "const X: i32 = 1;", "new_string": "const X: i32 = 2;"}
            ]}),
            &ctx,
        )
        .await
        .expect_err("a structural batch that breaks the parse must be rejected");

    let msg = err.to_string();
    assert!(
        msg.contains("edit[0]"),
        "must name the structural edit; got: {msg}"
    );
    assert!(
        msg.contains("left the file syntactically invalid"),
        "got: {msg}"
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        before,
        "the safe edit of the batch must not be applied either"
    );
}

#[tokio::test]
async fn a_structural_batch_names_the_edit_that_holds_the_structural_change() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let before = "const X: i32 = 1;\nfn a() {\n    1;\n}\n";
    std::fs::write(&path, before).unwrap();

    let err = EditFile
        .call(
            json!({"path": "src/lib.rs", "edits": [
                {"old_string": "const X: i32 = 1;", "new_string": "const X: i32 = 2;"},
                {"old_string": "fn a() {\n    1;\n}", "new_string": "fn b( {\n    2;\n}"}
            ]}),
            &ctx,
        )
        .await
        .expect_err("the batch breaks the parse through its second edit");

    let msg = err.to_string();
    assert!(
        msg.contains("edit[1]"),
        "must name the structural edit at index 1: {msg}"
    );
    assert!(
        !msg.contains("edit[0]"),
        "the safe edit is not the culprit: {msg}"
    );
    let hint = err
        .downcast_ref::<RecoverableError>()
        .and_then(|r| r.hint().map(str::to_string))
        .unwrap_or_default();
    assert!(
        hint.contains("edit_code("),
        "the rejection names the edit_code call that fits: {hint}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
}

#[tokio::test]
async fn a_batch_with_several_structural_edits_says_how_many_and_which_is_first() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let before = "fn a() {\n    1;\n}\nfn c() {\n    3;\n}\n";
    std::fs::write(&path, before).unwrap();

    let err = EditFile
        .call(
            json!({"path": "src/lib.rs", "edits": [
                {"old_string": "fn a() {\n    1;\n}", "new_string": "fn b() {\n    2;\n}"},
                {"old_string": "fn c() {\n    3;\n}", "new_string": "fn d( {\n    4;\n}"}
            ]}),
            &ctx,
        )
        .await
        .expect_err("the second structural edit breaks the parse");

    let msg = err.to_string();
    assert!(
        msg.contains("2 structural edits in this batch (the first is edit[0])"),
        "the parse error belongs to the batch, so the message says so: {msg}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
}

#[tokio::test]
async fn a_multiline_edit_with_no_definition_that_breaks_the_parse_is_written_with_the_warning() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "const A: [i32; 2] = [\n    1,\n    2,\n];\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "    1,\n    2,\n];",
                "new_string": "    1,\n    2,\n"
            }),
            &ctx,
        )
        .await
        .expect("an edit with no definition keyword is not structural, so it is written");

    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "const A: [i32; 2] = [\n    1,\n    2,\n\n"
    );
    assert!(
        result.to_string().contains("syntax error"),
        "the parse error is reported as a warning: {result}"
    );
}

#[tokio::test]
async fn a_python_structural_edit_with_only_an_indentation_error_is_written_with_the_warning() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("app.py");
    std::fs::write(&path, "def f():\n    return 1\ndef g():\n    return 2\n").unwrap();
    let post = "def f():\n    return 1\ndef h():\n    return 2\n  x = 3\n";
    assert!(
        !crate::ast::has_syntax_errors(post, "python"),
        "fixture is no longer tree-sitter-invisible; pick a new one"
    );

    let result = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "old_string": "def g():\n    return 2",
                "new_string": "def h():\n    return 2\n  x = 3"
            }),
            &ctx,
        )
        .await
        .expect("an indentation error alone must not reject the write");

    assert!(
        result["warning"]
            .as_str()
            .is_some_and(|w| w.contains("syntax")),
        "the indentation error must warn, got: {result}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), post);
}

#[tokio::test]
async fn a_non_structural_edit_that_breaks_syntax_still_writes_and_warns() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "fn a() {\n    1;\n}\n").unwrap();

    let result = EditFile
        .call(
            json!({"path": "src/lib.rs", "old_string": "1;", "new_string": "1; {"}),
            &ctx,
        )
        .await
        .expect("a single-line edit keeps write-then-warn");

    assert!(
        result["warning"]
            .as_str()
            .is_some_and(|w| w.contains("syntax")),
        "got: {result}"
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "fn a() {\n    1; {\n}\n"
    );
}

#[tokio::test]
async fn a_structural_edit_recovered_through_decoded_quotes_that_breaks_the_parse_writes_nothing() {
    // `old_string` carries over-escaped quotes, so the raw match fails and the quote-decoding
    // recovery matches once. A structural edit that leaves a parse error must not be written on
    // that route either.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let before = "fn foo() {\n    println!(\"hi\");\n}\n";
    std::fs::write(&path, before).unwrap();

    let err = EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "fn foo() {\n    println!(\\\"hi\\\");\n}",
                "new_string": "fn baz( {\n    println!(\\\"hi\\\");\n}"
            }),
            &ctx,
        )
        .await
        .expect_err(
            "a structural edit that breaks the parse must be rejected on the recovery route",
        );

    assert!(
        err.to_string()
            .contains("left the file syntactically invalid"),
        "got: {err}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
}

#[tokio::test]
async fn a_structural_edit_recovered_through_decoded_escapes_that_breaks_the_parse_writes_nothing()
{
    // `old_string` and `new_string` carry literal backslash-n sequences, so the raw match fails
    // and the escape-decoding recovery matches once.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let before = "fn foo() {\n    bar();\n}\n";
    std::fs::write(&path, before).unwrap();

    let err = EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "fn foo() {\\n    bar();\\n}",
                "new_string": "fn baz( {\\n    bar();\\n}"
            }),
            &ctx,
        )
        .await
        .expect_err(
            "a structural edit that breaks the parse must be rejected on the recovery route",
        );

    assert!(
        err.to_string()
            .contains("left the file syntactically invalid"),
        "got: {err}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
}

// --- Frictionless escape-decode auto-repair (2026-06-09) ---

async fn repair_ctx(dir: &std::path::Path) -> ToolContext {
    std::fs::create_dir_all(dir.join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.to_path_buf())).await.unwrap();
    ToolContext {
        agent,
        lsp: LspManager::new_arc(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    }
}

#[tokio::test]
async fn edit_file_auto_repairs_literal_newline_in_new_string() {
    let dir = tempdir().unwrap();
    let ctx = repair_ctx(dir.path()).await;
    let src_file = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(src_file.parent().unwrap()).unwrap();
    std::fs::write(&src_file, "fn a() {}\n").unwrap();

    // new_string's line breaks arrived as literal backslash-n escapes; as-is the
    // insert collapses to one physical line and breaks syntax. The tool must
    // auto-decode the escapes and write valid multi-line code.
    let result = EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "fn a() {}",
                "new_string": "fn a() {\\n    let x = 1;\\n    let _ = x;\\n}"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let content = std::fs::read_to_string(&src_file).unwrap();
    assert!(content.contains("let x = 1;"), "body inserted: {content}");
    assert!(
        !content.contains("\\n"),
        "literal backslash-n must be decoded to real newlines: {content}"
    );
    assert!(
        result.get("note").is_some(),
        "a repair should surface a note: {result:?}"
    );
}

#[tokio::test]
async fn edit_file_matches_old_string_with_literal_newline_escapes() {
    let dir = tempdir().unwrap();
    let ctx = repair_ctx(dir.path()).await;
    let src_file = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(src_file.parent().unwrap()).unwrap();
    std::fs::write(&src_file, "fn a() {\n    let x = 1;\n}\n").unwrap();

    // old_string carries literal backslash-n where the file has real newlines.
    // Exact + whitespace-normalized matching both miss; the decode fallback
    // must recover the match.
    let result = EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "    let x = 1;\\n}",
                "new_string": "    let x = 2;\\n}"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let content = std::fs::read_to_string(&src_file).unwrap();
    assert!(
        content.contains("let x = 2;"),
        "decode-fallback match should apply the edit: {content}"
    );
    assert_eq!(
        result.get("applied_via").and_then(|v| v.as_str()),
        Some("escape-decoded match"),
        "should report the decode-fallback path: {result:?}"
    );
}
#[tokio::test]
async fn edit_file_recovers_over_escaped_quotes_single_line() {
    // Regression for the 5x cluster (docs/.../2026-06-16-edit-file-escaped-quote-recovery-design.md):
    // file holds plain quotes; old_string over-escapes them (no newline). The conservative
    // decode tier has nothing to decode, so the quote tier must recover the match.
    let dir = tempdir().unwrap();
    let ctx = repair_ctx(dir.path()).await;
    let src_file = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(src_file.parent().unwrap()).unwrap();
    std::fs::write(&src_file, "fn a() {\n    assert!(x, \"msg\");\n}\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "assert!(x, \\\"msg\\\");",
                "new_string": "assert!(y, \\\"msg\\\");"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let content = std::fs::read_to_string(&src_file).unwrap();
    assert!(
        content.contains("assert!(y, \"msg\");"),
        "quote-decode recovery should apply the edit with plain quotes: {content}"
    );
    assert_eq!(
        result.get("applied_via").and_then(|v| v.as_str()),
        Some("escape-decoded match (quotes)"),
        "should report the quote-decode recovery path: {result:?}"
    );
}

#[tokio::test]
async fn edit_file_recovers_over_escaped_quotes_with_newline() {
    // The literal tests.rs shape from the data: newline AND quotes both over-escaped.
    let dir = tempdir().unwrap();
    let ctx = repair_ctx(dir.path()).await;
    let src_file = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(src_file.parent().unwrap()).unwrap();
    std::fs::write(&src_file, "fn a() {\n    assert!(x, \"msg\");\n}\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "    assert!(x, \\\"msg\\\");\\n}",
                "new_string": "    assert!(y, \\\"msg\\\");\\n}"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let content = std::fs::read_to_string(&src_file).unwrap();
    assert!(
        content.contains("assert!(y, \"msg\");"),
        "newline+quote recovery should apply the edit: {content}"
    );
    assert_eq!(
        result.get("applied_via").and_then(|v| v.as_str()),
        Some("escape-decoded match (quotes)"),
        "should report the quote-decode recovery path: {result:?}"
    );
}

#[tokio::test]
async fn edit_file_leaves_genuine_escaped_quote_in_file_to_exact_path() {
    // Safety: a file that genuinely contains an escaped quote (a Rust string literal
    // `"a\"b"`) is matched by an exact old_string carrying the same `\"`. The exact path
    // must fire — the quote-recovery tier is never entered (no applied_via).
    let dir = tempdir().unwrap();
    let ctx = repair_ctx(dir.path()).await;
    let src_file = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(src_file.parent().unwrap()).unwrap();
    std::fs::write(&src_file, "fn a() {\n    let s = \"a\\\"b\";\n}\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "    let s = \"a\\\"b\";",
                "new_string": "    let s = \"a\\\"b\"; // edited"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let content = std::fs::read_to_string(&src_file).unwrap();
    assert!(
        content.contains("// edited"),
        "exact match should apply the edit: {content}"
    );
    assert!(
        result.get("applied_via").is_none(),
        "exact path must not route through any recovery tier: {result:?}"
    );
}

#[tokio::test]
async fn edit_file_ambiguous_quote_decode_does_not_apply() {
    // Safety: a quote-decoded old_string that matches >1 region with replace_all=false
    // must NOT be written by the recovery tier — it falls through to not-found.
    let dir = tempdir().unwrap();
    let ctx = repair_ctx(dir.path()).await;
    let src_file = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(src_file.parent().unwrap()).unwrap();
    std::fs::write(
        &src_file,
        "fn a() {\n    let s = \"x\";\n    let t = \"x\";\n}\n",
    )
    .unwrap();

    let result = EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "\\\"x\\\"",
                "new_string": "\\\"REPLACED\\\""
            }),
            &ctx,
        )
        .await;

    assert!(
        result.is_err(),
        "ambiguous quote-decode must not silently apply: {result:?}"
    );
    let content = std::fs::read_to_string(&src_file).unwrap();
    assert!(
        !content.contains("REPLACED"),
        "no write should occur on an ambiguous decode: {content}"
    );
    assert_eq!(
        content.matches("\"x\"").count(),
        2,
        "both original occurrences must be untouched: {content}"
    );
}

#[tokio::test]
async fn edit_file_preserves_legitimate_backslash_n_in_valid_edit() {
    let dir = tempdir().unwrap();
    let ctx = repair_ctx(dir.path()).await;
    let src_file = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(src_file.parent().unwrap()).unwrap();
    std::fs::write(&src_file, "fn a() { let s = \"x\"; }\n").unwrap();

    // The new_string is valid as-is and legitimately contains a \n escape inside
    // a Rust string literal. The repair must NOT trigger (no syntax error) and
    // must leave the escape intact.
    EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "let s = \"x\";",
                "new_string": "let s = \"line1\\nline2\";"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let content = std::fs::read_to_string(&src_file).unwrap();
    assert!(
        content.contains("line1\\nline2"),
        "a legitimate \\n inside a string literal must be preserved verbatim: {content}"
    );
}

#[tokio::test]
async fn edit_file_prepend_adds_text_at_start() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "line two\n").unwrap();

    let result = EditFile
        .call(
            json!({"path": "test.txt", "insert": "prepend", "new_string": "line one\n"}),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok");
    let content = std::fs::read_to_string(&file).unwrap();
    assert_eq!(content, "line one\nline two\n");
}

#[tokio::test]
async fn edit_file_append_adds_text_at_end() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "line one\n").unwrap();

    let result = EditFile
        .call(
            json!({"path": "test.txt", "insert": "append", "new_string": "line two\n"}),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok");
    let content = std::fs::read_to_string(&file).unwrap();
    assert_eq!(content, "line one\nline two\n");
}

#[tokio::test]
async fn edit_file_insert_without_old_string_ok() {
    // insert mode should not require old_string
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "existing\n").unwrap();

    let result = EditFile
        .call(
            json!({"path": "test.txt", "insert": "prepend", "new_string": "header\n"}),
            &ctx,
        )
        .await;

    assert!(result.is_ok(), "should succeed without old_string");
}

#[tokio::test]
async fn edit_file_applies_a_def_keyword_edit_on_an_lsp_language() {
    // A structural rename that parses is applied, not refused.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "fn foo() {\n    old();\n}\n").unwrap();

    EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "fn foo() {\n    old();\n}",
                "new_string": "fn bar() {\n    old();\n}"
            }),
            &ctx,
        )
        .await
        .expect("a structural rename that parses must be applied");

    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "fn bar() {\n    old();\n}\n"
    );
}

#[tokio::test]
async fn edit_file_allows_body_edit_on_lsp_language() {
    // Diff-aware guard (spec 2026-06-16): a multi-line edit whose definition line
    // (`fn foo() {`) is byte-identical in old/new is a body edit, not a structural
    // rewrite — it is applied, not blocked.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "fn foo() {\n    old();\n}\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "fn foo() {\n    old();\n}",
                "new_string": "fn foo() {\n    new();\n}"
            }),
            &ctx,
        )
        .await;

    assert!(
        result.is_ok(),
        "body edit with unchanged signature should apply: {result:?}"
    );
    let after = std::fs::read_to_string(&path).unwrap();
    assert!(
        after.contains("new()"),
        "edit should have applied, got: {after}"
    );
}

#[tokio::test]
async fn edit_file_passes_non_lsp_language() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("script.lua");
    std::fs::write(&path, "function greet()\n    print('hi')\nend\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": "script.lua",
                "old_string": "function greet()\n    print('hi')\nend",
                "new_string": "function greet()\n    print('hello')\nend"
            }),
            &ctx,
        )
        .await;

    assert!(
        result.is_ok(),
        "should allow structural edit on non-LSP language: {:?}",
        result.err()
    );
}

#[tokio::test]
async fn edit_file_passes_no_def_keyword() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "use crate::{\n    Foo,\n    Bar,\n};\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "use crate::{\n    Foo,\n    Bar,\n}",
                "new_string": "use crate::{\n    Foo,\n    Bar,\n    Baz,\n}"
            }),
            &ctx,
        )
        .await;

    assert!(
        result.is_ok(),
        "should allow import list edit (no def keyword): {:?}",
        result.err()
    );
}

/// End-to-end version of `find_def_keyword_ignores_a_keyword_inside_an_identifier`:
/// a real multi-line edit whose only keyword-looking text is an identifier must go
/// through the tool, not just the matcher.
///
/// This is the edit that was actually refused: adding two assertion lines to a
/// test, where a local binding named `via_trait` made the guard see `trait `.
#[tokio::test]
async fn edit_file_allows_a_multiline_edit_whose_only_keyword_is_inside_an_identifier() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "fn t() {\n    let a = one();\n    let b = two();\n}\n",
    )
    .unwrap();

    let result = EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "    let a = one();\n    let b = two();",
                "new_string": "    let a = one();\n    let b = two();\n    let via_trait = seam(&a);\n    let my_fn = pick(&b);"
            }),
            &ctx,
        )
        .await;

    assert!(
        result.is_ok(),
        "identifiers containing `trait `/`fn ` are not definitions: {:?}",
        result.err()
    );
}

/// A multi-line edit that really does introduce a definition is applied when the result
/// parses: the agent asked for the new `fn`, and the edit leaves no parse error behind. (The
/// text lands where `old_string` says; `edit_code` places a symbol by name when that matters.)
#[tokio::test]
async fn edit_file_applies_a_multiline_edit_that_introduces_a_definition() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "fn t() {\n    let a = one();\n    let b = two();\n}\n",
    )
    .unwrap();

    EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "    let a = one();\n    let b = two();",
                "new_string": "    let a = one();\n    let b = two();\n}\n\nfn spliced() {\n    let c = three();"
            }),
            &ctx,
        )
        .await
        .expect("a new definition that parses must be applied");

    let after = std::fs::read_to_string(&path).unwrap();
    assert!(after.contains("fn spliced()"), "got: {after:?}");
}

#[tokio::test]
async fn edit_file_passes_multiline_non_source() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("README.txt");
    std::fs::write(&path, "line one\nline two\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": "README.txt",
                "old_string": "line one\nline two",
                "new_string": "updated one\nupdated two"
            }),
            &ctx,
        )
        .await;

    assert!(
        result.is_ok(),
        "should allow multi-line edit on non-source file: {:?}",
        result.err()
    );
}

#[tokio::test]
async fn edit_file_md_gate_no_longer_blocks_non_insert() {
    // Since Task 8, plain old_string/new_string on .md is no longer gated at all —
    // only heading/action/heading-addressed edits[] trip the markdown
    // redirect. This is the negation of the old gate this test used to assert.
    let (dir, ctx) = project_ctx().await;
    let md = dir.path().join("test.md");
    std::fs::write(&md, "# Title\ncontent\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": md.to_str().unwrap(),
                "old_string": "content",
                "new_string": "new content"
            }),
            &ctx,
        )
        .await;

    assert!(
        result.is_ok(),
        "edit_file should no longer gate plain text edits on .md files: {:?}",
        result
    );
    let body = std::fs::read_to_string(&md).unwrap();
    assert!(
        body.contains("new content"),
        "edit should have applied: {body}"
    );
}

#[tokio::test]
async fn edit_file_md_gate_allows_prepend() {
    let (dir, ctx) = project_ctx().await;
    let md = dir.path().join("test.md");
    std::fs::write(&md, "# Title\ncontent\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": md.to_str().unwrap(),
                "insert": "prepend",
                "new_string": "---\nfrontmatter\n---\n"
            }),
            &ctx,
        )
        .await;

    assert!(result.is_ok(), "edit_file prepend should be allowed on .md");
}

#[tokio::test]
async fn edit_file_md_gate_allows_append() {
    let (dir, ctx) = project_ctx().await;
    let md = dir.path().join("test.md");
    std::fs::write(&md, "# Title\ncontent\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": md.to_str().unwrap(),
                "insert": "append",
                "new_string": "\n## Footer\n"
            }),
            &ctx,
        )
        .await;

    assert!(result.is_ok(), "edit_file append should be allowed on .md");
}

#[tokio::test]
async fn edit_file_null_new_string_errors() {
    // Bug: `new_string: null` was silently treated as "" (deletion) because
    // `input["new_string"].as_str().unwrap_or("")` returns "" for JSON null.
    // It must error instead — silent deletion is a footgun.
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("test.txt");
    std::fs::write(&file, "hello world\n").unwrap();

    let err = EditFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "old_string": "hello",
                "new_string": null
            }),
            &ctx,
        )
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("required"),
        "should error that new_string is required, got: {msg}"
    );
    // File must be untouched — no silent deletion.
    let content = std::fs::read_to_string(&file).unwrap();
    assert_eq!(content, "hello world\n");
}

#[tokio::test]
async fn edit_file_warns_on_syntax_error_after_edit() {
    // An edit that breaks syntax should not fail (non-fatal) but should
    // return {"status":"ok","warning":"..."} so the agent immediately knows.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("app.py");
    std::fs::write(&path, "x = 1\ny = 2\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "old_string": "x = 1",
                "new_string": "x = ("          // unclosed paren — invalid Python
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(
        result["status"], "ok",
        "syntax error is non-fatal; should not return Err"
    );
    let warning = result["warning"].as_str().unwrap_or("");
    assert!(
        warning.contains("syntax"),
        "warning should mention 'syntax', got: {warning:?}"
    );
}
#[tokio::test]
async fn edit_file_warns_on_a_python_dedent_tree_sitter_does_not_flag() {
    // The edit dedents to column 2, a level no enclosing block sits at, so CPython raises
    // `IndentationError` at import. tree-sitter-python recovers from it without an ERROR
    // node, which is why the fixture's post-image is asserted clean under `has_syntax_errors`
    // first: if a grammar upgrade ever starts flagging it, this test would pass on the old
    // check and stop guarding `has_indentation_errors`, so it must fail loudly instead.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("app.py");
    std::fs::write(&path, "def f():\n    return 1\ndef g():\n    return 2\n").unwrap();
    let post = "def f():\n    return 1\ndef g():\n    return 2\n  x = 3\n";
    assert!(
        !crate::ast::has_syntax_errors(post, "python"),
        "fixture is no longer tree-sitter-invisible; pick a new one"
    );

    let result = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "old_string": "    return 2",
                "new_string": "    return 2\n  x = 3"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok", "the warning is non-fatal");
    assert!(
        result["warning"]
            .as_str()
            .is_some_and(|w| w.contains("syntax")),
        "a dedent no block has must warn, got: {result}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), post);
}

#[tokio::test]
async fn edit_file_stays_silent_on_a_python_edit_that_indents_cleanly() {
    // Control for the test above, and the guard for the opposite direction: a warning that
    // fires on every Python edit would satisfy that test too.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("app.py");
    std::fs::write(&path, "def f():\n    return 1\ndef g():\n    return 2\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "old_string": "    return 2",
                "new_string": "    if True:\n        return 2"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok");
    assert!(
        result["warning"].is_null(),
        "a clean edit must not warn: {result}"
    );
}
#[tokio::test]
async fn edit_file_stays_silent_on_a_file_tree_sitter_already_cannot_parse() {
    // Friction U-59: three edits to bash files that `bash -n` accepts came back with `syntax error
    // detected after edit`. The warning is documented as "the edit introduced parse errors", but
    // the exact-match path asked only about the file AFTER the edit. tree-sitter-bash cannot parse
    // `$((10#$2 * 1440))` or `${V:+$V;}`, so every single edit to scripts/slot-pool.sh,
    // scripts/worktree-remove.sh or scripts/wine-env.sh warned, whatever it changed. The fixture is
    // the real block of scripts/slot-pool.sh; its pre-image is asserted unparseable first, so the
    // test cannot pass because tree-sitter learned the syntax.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("pool.sh");
    let pre = concat!(
        "slot_stamp_older_than() {\n",
        "    case \"$2\" in ''|*[!0-9]*) return 1 ;; esac\n",
        "    [ \"$((10#$2))\" -gt 0 ] || return 1\n",
        "    [ -e \"$1\" ] || return 1\n",
        "    [ -n \"$(find \"$1\" -maxdepth 0 -mmin \"+$((10#$2 * 1440))\" 2>/dev/null)\" ]\n",
        "}\n",
        "marker=1\n",
    );
    assert!(
        crate::ast::has_syntax_errors(pre, "bash"),
        "fixture is no longer tree-sitter-invisible; pick a new one"
    );
    std::fs::write(&path, pre).unwrap();

    let result = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "old_string": "marker=1",
                "new_string": "marker=2"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        result["warning"].is_null(),
        "an edit that adds no parse error to an already unparseable file must not warn: {result}"
    );
    assert!(std::fs::read_to_string(&path)
        .unwrap()
        .ends_with("marker=2\n"));
}

#[tokio::test]
async fn edit_file_still_warns_when_an_edit_breaks_a_bash_file_that_parsed() {
    // Guard for the opposite direction of the test above: the fix must keep the warning for an
    // edit that introduces the error, or `ok` on every edit would satisfy it.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("run.sh");
    std::fs::write(&path, "x=1\necho \"$x\"\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "old_string": "x=1",
                "new_string": "if [ 1 -eq 1 ]; then"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok", "the warning is non-fatal");
    assert!(
        result["warning"]
            .as_str()
            .is_some_and(|w| w.contains("syntax")),
        "an edit that opens an `if` and never closes it must warn, got: {result}"
    );
}

#[tokio::test]
async fn edit_file_writes_a_literal_unicode_escape_as_written_in_every_argument_form() {
    // d40b30a3: a typed backslash-u arrived on disk as the decoded character. Driving the
    // server over stdio with the six characters correctly JSON-escaped showed it writes them
    // literally, so the decode happens upstream of codescout. This pins the server's half in
    // the three shapes `edit_file` accepts, so a decode added on any of those paths reds here.
    // The third form is `optional_array_param`'s re-parse of an array that arrives as a JSON
    // string: one decode is JSON's own, and a second would be this bug.
    const LIT: &str = "\\u2019";
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("lit.txt");
    std::fs::write(&path, "A: x\nB: x\nC: x\n").unwrap();
    let p = path.to_str().unwrap();

    EditFile
        .call(
            json!({"path": p, "old_string": "A: x", "new_string": format!("A: don{LIT}t")}),
            &ctx,
        )
        .await
        .unwrap();
    EditFile
        .call(
            json!({"path": p, "edits": [{"old_string": "B: x", "new_string": format!("B: don{LIT}t")}]}),
            &ctx,
        )
        .await
        .unwrap();
    let stringified =
        json!([{"old_string": "C: x", "new_string": format!("C: don{LIT}t")}]).to_string();
    EditFile
        .call(json!({"path": p, "edits": stringified}), &ctx)
        .await
        .unwrap();

    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        format!("A: don{LIT}t\nB: don{LIT}t\nC: don{LIT}t\n")
    );
}

/// `optional_array_param` coerces a JSON-array STRING to an array and answers `None` for a string
/// that does not parse. The caller then fell through to the single-edit path and was told
/// `missing 'old_string' parameter`: a message about a parameter it never meant to send. The
/// field logs show 25 of 41 such errors carrying `edits` as `[{"new_string">…`, the `":` lost.
/// `docs/issues/archive/2026-10-26-edit-file-drops-an-unparseable-edits-string-and-reports-a-missing-old-string.md`
#[tokio::test]
async fn an_unparseable_edits_string_is_refused_by_naming_edits() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("e.txt");
    std::fs::write(&path, "keep\n").unwrap();

    let err = EditFile
        .call(
            json!({"path": path.to_str().unwrap(), "edits": r#"[{"new_string">x"#}),
            &ctx,
        )
        .await
        .expect_err("a batch that cannot be parsed must not run as a single edit");

    let msg = format!("{err:#}");
    assert!(
        msg.contains("edits") && !msg.contains("missing 'old_string'"),
        "the refusal must name `edits`, not a parameter the caller never sent, got: {msg}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep\n");
}

/// 23 of the 37 field refusals of `edits` (2026-11-09 to 2026-11-28) are one damage: every
/// `": "` after `old_string` or `new_string` arrived as `>`. The text is intact, so the string has
/// one correct reading. The call runs, as for `limit` and `offset`.
#[tokio::test]
async fn an_edits_string_whose_keys_lost_their_colon_is_read_and_applied() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("c.txt");
    std::fs::write(&path, "alpha\nbeta\n").unwrap();

    let damaged =
        r#"[{"old_string">alpha", "new_string">ALPHA"}, {"old_string">beta", "new_string">BETA"}]"#;
    EditFile
        .call(
            json!({"path": path.to_str().unwrap(), "edits": damaged}),
            &ctx,
        )
        .await
        .expect("a string with one correct reading must run");

    assert_eq!(std::fs::read_to_string(&path).unwrap(), "ALPHA\nBETA\n");
}

#[tokio::test]
async fn an_edits_string_with_collapsed_separators_and_line_feeds_preserves_the_text() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("c.txt");
    std::fs::write(&path, "alpha\n\"quote\" and \\n literal\nomega\n").unwrap();

    let damaged = r#"[
        {"new_string">ALPHA
\"quote\" and \\n literal", "old_string">alpha
\"quote\" and \\n literal"},
        {"old_string">omega", "new_string">OMEGA"}
    ]"#;
    let answer = EditFile
        .call(
            json!({"path": path.to_str().unwrap(), "edits": damaged}),
            &ctx,
        )
        .await
        .expect("line-feed escaping preserves the intended edit");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "ALPHA\n\"quote\" and \\n literal\nOMEGA\n"
    );
    assert!(answer["corrections"]["edits"].is_string(), "{answer}");
}

#[tokio::test]
async fn a_damaged_edits_string_with_duplicate_keys_writes_nothing() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("c.txt");
    std::fs::write(&path, "keep\n").unwrap();

    let damaged = r#"[{"old_string">other", "old_string">keep", "new_string">first
second"}]"#;
    let error = EditFile
        .call(
            json!({"path": path.to_str().unwrap(), "edits": damaged}),
            &ctx,
        )
        .await
        .expect_err("duplicate edit keys do not have one reading");
    assert!(format!("{error:#}").contains("edits could not be read"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep\n");
}

/// The repair is a fallback for a string that does not parse. A valid string, and a native
/// array, that contain the damaged-looking text as CONTENT must reach the file untouched.
#[tokio::test]
async fn a_valid_edits_array_that_contains_the_damaged_text_is_not_repaired() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("v.txt");
    std::fs::write(&path, "x\n").unwrap();
    let literal = r#"["old_string">"#;

    EditFile
        .call(
            json!({"path": path.to_str().unwrap(),
                   "edits": json!([{"old_string": "x", "new_string": literal}]).to_string()}),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        format!("{literal}\n")
    );
}

/// A damaged string that is still unreadable after the repair stays refused, names `edits`,
/// and leaves the file alone: the repair never guesses past the one reading.
#[tokio::test]
async fn a_damaged_edits_string_that_stays_unreadable_is_refused_and_changes_nothing() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("u.txt");
    std::fs::write(&path, "keep\n").unwrap();

    // Cut off inside the second value: no reading can close it.
    let cut = r#"[{"old_string">keep", "new_string">KEEP"}, {"old_string">ke"#;
    let err = EditFile
        .call(json!({"path": path.to_str().unwrap(), "edits": cut}), &ctx)
        .await
        .expect_err("a truncated batch must not run");

    assert!(
        format!("{err:#}").contains("edits could not be read"),
        "got: {err:#}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep\n");
}

/// A client whose JSON got mangled may send `edits` as a broken string and lose `path` into
/// it (2026-12-15: `{"edits":"[{\"new_string\">\"","old_string":""}`). The refusal named a
/// missing `path`, which sends the caller to add a `path` to a call whose real fault is that
/// `edits` did not parse. It must name `edits`, and may then also say `path` is absent.
#[tokio::test]
async fn a_broken_edits_string_with_no_path_is_named_as_the_fault() {
    let (_dir, ctx) = project_ctx().await;
    let err = EditFile
        .call(
            json!({"edits": r#"[{"new_string">""#, "old_string": ""}),
            &ctx,
        )
        .await
        .expect_err("a call with no readable path and no readable edits must not run");
    let text = format!("{err:#}");
    assert!(text.contains("edits could not be read"), "got: {text}");
    assert!(
        text.contains("path"),
        "the missing path stays named: {text}"
    );
}

/// The other side of the same order: no `edits` at all still reports the missing `path`.
#[tokio::test]
async fn a_call_with_no_path_and_no_edits_still_reports_the_missing_path() {
    let (_dir, ctx) = project_ctx().await;
    let err = EditFile
        .call(json!({"old_string": "a", "new_string": "b"}), &ctx)
        .await
        .expect_err("no path");
    assert!(format!("{err:#}").contains("path"), "got: {err:#}");
    assert!(
        !format!("{err:#}").contains("edits could not be read"),
        "got: {err:#}"
    );
}

/// A batch miss used to say only `edit[i]: old_string not found` and `Batch aborted`, so the
/// caller resent the whole batch with changed text. The single-edit path already names the
/// file and the nearest content; the batch path must say the same, keyed by edit index.
/// `docs/issues/archive/2026-10-26-edit-file-batch-misses-carry-no-path-nearest-content-or-match-lines.md`
#[tokio::test]
async fn a_batch_miss_names_the_file_and_the_nearest_content() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("m.txt");
    std::fs::write(&path, "fn a() {\n    let x = 1;\n}\n").unwrap();

    // Exact `matches` fails: the middle line names `y`, the file names `x`. (A difference in
    // indentation alone is recovered in batch mode now: see the `a_batch_edit_applies_…` tests.)
    let err = EditFile
        .call(
            json!({"path": path.to_str().unwrap(),
                   "edits": [{"old_string": "fn a() {\n    let y = 1;\n}", "new_string": "z"}]}),
            &ctx,
        )
        .await
        .expect_err("text that is not in the file is a miss in batch mode");

    let msg = format!("{err:#}");
    assert!(
        msg.contains("edit[0]: old_string not found in"),
        "got: {msg}"
    );
    assert!(msg.contains("m.txt"), "must name the file, got: {msg}");
    assert!(
        msg.contains("Nearest content at lines"),
        "must show the nearest content, got: {msg}"
    );
}

/// A refusal whose nearest window is a few characters off names the characters, with a few
/// characters of their neighbours, so the retry needs no `read_file`.
/// `docs/boxes/quality/bugs/2026-12-16-edit-file-edit-stale-match-310-failures-in-158-sessions-1-8.md`
#[test]
fn differing_characters_line_names_the_slip_with_its_neighbours() {
    let line = differing_characters_line(
        "fn a() {\n    let y = 1;\n}",
        10,
        "fn a() {\n    let x = 1;\n}",
    )
    .unwrap();
    assert_eq!(
        line,
        "Differs at line 11: the file has \"let x = 1\" where old_string has \"let y = 1\""
    );
}

/// A blank line of `old_string` equals every blank line of the file, so a window of blank lines tied
/// with the real near miss and won as the first. Blank lines carry no evidence of where the text is.
/// `docs/boxes/quality/frictions/2026-12-17-edit-file-nearest-content-hint-shows-blank-lines-when-old.md`
#[test]
fn the_nearest_window_is_the_one_with_text_in_common_not_a_run_of_blank_lines() {
    let mut file = String::from("}\n\n\n\nfn pad() {}\n");
    for _ in 0..4 {
        file.push_str("let filler = 0;\n");
    }
    file.push_str("    a();\n    b();\n");

    let (start, end, text) = nearest_window_hint(&file, "    a();\n\n    b();").unwrap();

    assert!(
        text.contains("a();") && text.contains("b();"),
        "the hint must name the lines that hold `a();` and `b();`, got lines {start}-{end}: {text:?}"
    );
}

/// A window that shares only blank lines with `old_string` is no near miss at all.
#[test]
fn a_window_that_shares_only_blank_lines_is_no_hint() {
    assert_eq!(nearest_window_hint("x\n\n\ny\n", "p\n\nq"), None);
}

#[test]
fn differing_characters_line_names_a_character_the_agent_dropped() {
    let line = differing_characters_line("see `foo` now", 3, "see (`foo` now").unwrap();
    assert_eq!(
        line,
        "Differs at line 3: the file has \"see (`foo\" where old_string has \"see `foo\""
    );
}

#[test]
fn differing_characters_line_names_two_lines_and_counts_the_rest() {
    let old = "aaaaaaaaaaaaaaaaaaaa1\nbbbbbbbbbbbbbbbbbbbb2\ncccccccccccccccccccc3\ndddddddddddddddddddd4";
    let win = "aaaaaaaaaaaaaaaaaaaa9\nbbbbbbbbbbbbbbbbbbbb9\ncccccccccccccccccccc9\ndddddddddddddddddddd4";
    let line = differing_characters_line(old, 5, win).unwrap();
    assert!(line.starts_with("Differs at line 5: "), "got: {line}");
    assert!(line.contains("; line 6: "), "got: {line}");
    assert!(line.ends_with("(1 more line differs)"), "got: {line}");
}

#[test]
fn differing_characters_line_is_silent_when_the_text_is_not_a_near_miss() {
    assert_eq!(
        differing_characters_line("let x = 1;", 1, "something else entirely"),
        None
    );
    // another line count: not one window of the same shape
    assert_eq!(differing_characters_line("a\nb", 1, "a"), None);
    // equal text: nothing differs
    assert_eq!(differing_characters_line("same", 1, "same"), None);
}

/// The single-edit and the batch refusal both end with the line that names the characters.
#[tokio::test]
async fn a_near_miss_refusal_names_the_differing_characters_single_and_batch() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("m.txt");
    std::fs::write(&path, "fn a() {\n    let x = 1;\n}\n").unwrap();
    let p = path.to_str().unwrap();
    let want = "Differs at line 2: the file has \"let x = 1\" where old_string has \"let y = 1\"";

    let single = EditFile
        .call(
            json!({"path": p, "old_string": "fn a() {\n    let y = 1;\n}", "new_string": "z"}),
            &ctx,
        )
        .await
        .expect_err("text that is not in the file is a miss");
    let msg = format!("{single:#}");
    assert!(msg.contains(want), "single path, got: {msg}");

    let batch = EditFile
        .call(
            json!({"path": p,
                   "edits": [{"old_string": "fn a() {\n    let y = 1;\n}", "new_string": "z"}]}),
            &ctx,
        )
        .await
        .expect_err("text that is not in the file is a miss in batch mode");
    let msg = format!("{batch:#}");
    assert!(msg.contains(want), "batch path, got: {msg}");

    // A miss with no near window keeps the refusal as it was.
    let far = EditFile
        .call(
            json!({"path": p, "old_string": "nothing like it", "new_string": "z"}),
            &ctx,
        )
        .await
        .expect_err("a far miss");
    let msg = format!("{far:#}");
    assert!(!msg.contains("Differs at"), "far miss, got: {msg}");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "fn a() {\n    let x = 1;\n}\n",
        "a refusal writes nothing"
    );
}

/// An ambiguous batch edit must list the lines it matched, as the single-edit path does.
#[tokio::test]
async fn a_batch_ambiguity_lists_the_match_lines() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("d.txt");
    std::fs::write(&path, "dup\nx\ndup\n").unwrap();

    let err = EditFile
        .call(
            json!({"path": path.to_str().unwrap(),
                   "edits": [{"old_string": "dup", "new_string": "y"}]}),
            &ctx,
        )
        .await
        .expect_err("two matches without replace_all is ambiguous");

    let msg = format!("{err:#}");
    assert!(
        msg.contains("edit[0]: old_string found 2 times (lines 1, 3)"),
        "got: {msg}"
    );
}

/// The batch applies edits to an in-memory copy, so for edit `i > 0` the line numbers count the
/// content after the earlier edits, not the file on disk. The message has to say so.
#[tokio::test]
async fn a_later_batch_miss_says_its_lines_follow_the_earlier_edits() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("l.txt");
    std::fs::write(&path, "one\ntwo\nthree\n").unwrap();

    let err = EditFile
        .call(
            json!({"path": path.to_str().unwrap(),
                   "edits": [{"old_string": "one", "new_string": "1\n1b"},
                             {"old_string": "tree", "new_string": "3"}]}),
            &ctx,
        )
        .await
        .expect_err("edit 1 has no match");

    let msg = format!("{err:#}");
    assert!(
        msg.contains("edit[1]: old_string not found in"),
        "got: {msg}"
    );
    assert!(
        msg.contains("after the 1 earlier edit"),
        "edit[1] must say its line numbers follow edit 0, got: {msg}"
    );
}

#[tokio::test]
async fn an_edits_value_that_is_neither_an_array_nor_a_json_array_string_is_refused_by_naming_edits(
) {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("e.txt");
    std::fs::write(&path, "keep\n").unwrap();

    for bad in [json!(5), json!({"old_string": "keep"}), json!("{\"a\": 1}")] {
        let err = EditFile
            .call(
                json!({"path": path.to_str().unwrap(), "edits": bad.clone()}),
                &ctx,
            )
            .await
            .expect_err("a non-array `edits` must be refused");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("edits") && !msg.contains("missing 'old_string'"),
            "edits={bad}: the refusal must name `edits`, got: {msg}"
        );
    }
}

/// The control for the two above: a `null` `edits` is an absent one, so the single-edit form
/// beside it still runs. A fix that refused every non-array `edits` would break callers that
/// send `edits: null` next to `old_string`.
#[tokio::test]
async fn a_null_edits_beside_an_old_string_still_runs_the_single_edit() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("e.txt");
    std::fs::write(&path, "alpha\n").unwrap();

    EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "edits": null,
                "old_string": "alpha",
                "new_string": "beta"
            }),
            &ctx,
        )
        .await
        .expect("a null `edits` is absent");

    assert_eq!(std::fs::read_to_string(&path).unwrap(), "beta\n");
}

#[tokio::test]
async fn edit_file_escape_repair_decodes_a_newline_but_leaves_a_unicode_escape() {
    // The one place codescout decodes `new_string` at all: an edit that introduces a parse
    // error is retried with its escapes decoded. The over-escaped `\n` between the two
    // statements is what makes this one a parse error, so the repair really runs (asserted
    // through the note and through the decoded newline). The unicode escape inside the string
    // literal is Python source the caller meant, and must come through the repair untouched.
    const LIT: &str = "\\u2019";
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("rep.py");
    std::fs::write(&path, "x = 0\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "old_string": "x = 0",
                "new_string": format!(r#"x = "don{LIT}t"\ny = 2"#)
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        result.get("note").is_some(),
        "the repair path did not run, so this case guards nothing: {result}"
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "x = \"don\\u2019t\"\ny = 2\n"
    );
}

// ── EditFile — batch edits ────────────────────────────────────────────────

#[tokio::test]
async fn batch_edit_applies_all() {
    let (dir, ctx) = project_ctx().await;
    std::fs::write(dir.path().join("test.txt"), "# Title\nfoo\nbar\nbaz\n").unwrap();

    let _ = EditFile
        .call(
            json!({
                "path": dir.path().join("test.txt").to_str().unwrap(),
                "edits": [
                    {"old_string": "foo", "new_string": "FOO"},
                    {"old_string": "bar", "new_string": "BAR"},
                    {"old_string": "baz", "new_string": "BAZ"}
                ]
            }),
            &ctx,
        )
        .await
        .unwrap();

    let content = std::fs::read_to_string(dir.path().join("test.txt")).unwrap();
    assert!(content.contains("FOO"));
    assert!(content.contains("BAR"));
    assert!(content.contains("BAZ"));
}

#[tokio::test]
async fn batch_edit_string_coerced() {
    let (dir, ctx) = project_ctx().await;
    std::fs::write(dir.path().join("test.txt"), "# Title\nfoo\nbar\n").unwrap();

    // Simulate MCP client that stringifies array params
    let _ = EditFile
            .call(
                json!({
                    "path": dir.path().join("test.txt").to_str().unwrap(),
                    "edits": "[{\"old_string\":\"foo\",\"new_string\":\"FOO\"},{\"old_string\":\"bar\",\"new_string\":\"BAR\"}]"
                }),
                &ctx,
            )
            .await
            .unwrap();

    let content = std::fs::read_to_string(dir.path().join("test.txt")).unwrap();
    assert!(content.contains("FOO"), "first edit should apply");
    assert!(content.contains("BAR"), "second edit should apply");
}

#[tokio::test]
async fn batch_edit_atomic_rollback() {
    let (dir, ctx) = project_ctx().await;
    std::fs::write(dir.path().join("test.txt"), "# Title\nfoo\nbar\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": dir.path().join("test.txt").to_str().unwrap(),
                "edits": [
                    {"old_string": "foo", "new_string": "FOO"},
                    {"old_string": "nonexistent", "new_string": "X"}
                ]
            }),
            &ctx,
        )
        .await;

    assert!(result.is_err());
    let content = std::fs::read_to_string(dir.path().join("test.txt")).unwrap();
    assert!(
        content.contains("foo"),
        "first edit should have been rolled back"
    );
}

#[tokio::test]
async fn batch_edit_and_old_string_mutual_exclusion() {
    let (dir, ctx) = project_ctx().await;
    std::fs::write(dir.path().join("test.txt"), "# Title\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": dir.path().join("test.txt").to_str().unwrap(),
                "old_string": "foo",
                "new_string": "bar",
                "edits": [{"old_string": "x", "new_string": "y"}]
            }),
            &ctx,
        )
        .await;

    assert!(result.is_err());
}

#[tokio::test]
async fn batch_edit_line_shift() {
    let (dir, ctx) = project_ctx().await;
    std::fs::write(
        dir.path().join("test.txt"),
        "# Title\nline one\nline two\nline three\n",
    )
    .unwrap();

    let _ = EditFile
            .call(
                json!({
                    "path": dir.path().join("test.txt").to_str().unwrap(),
                    "edits": [
                        {"old_string": "line one", "new_string": "line one\nextra line a\nextra line b"},
                        {"old_string": "line three", "new_string": "line three updated"}
                    ]
                }),
                &ctx,
            )
            .await
            .unwrap();

    let content = std::fs::read_to_string(dir.path().join("test.txt")).unwrap();
    assert!(content.contains("extra line a"));
    assert!(content.contains("extra line b"));
    assert!(content.contains("line three updated"));
}

#[tokio::test]
async fn batch_edit_applies_a_structural_rewrite() {
    // A signature change (rename) in batch mode is structural. It parses, so it is applied.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src").join("lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "pub fn foo() {\n    println!(\"old\");\n}\n\npub fn bar() {}\n",
    )
    .unwrap();

    EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "edits": [
                    {
                        "old_string": "pub fn foo() {\n    println!(\"old\");\n}",
                        "new_string": "pub fn renamed() {\n    println!(\"old\");\n}"
                    }
                ]
            }),
            &ctx,
        )
        .await
        .expect("a structural rename that parses must be applied in a batch");

    let after = std::fs::read_to_string(&path).unwrap();
    assert!(after.contains("pub fn renamed()"), "got: {after:?}");
    assert!(!after.contains("pub fn foo()"), "got: {after:?}");
}

#[tokio::test]
async fn batch_edit_applies_new_symbol_introduction_via_new_string() {
    // BUG-050 shape: a single-line old_string paired with a multi-line new_string that declares a
    // new function. The result parses, so the batch is applied; a result that did not parse would
    // be rejected (see `a_structural_batch_that_breaks_the_parse_writes_nothing`).
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src").join("lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "pub fn anchor() {}\n").unwrap();

    EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "edits": [
                    {
                        "old_string": "pub fn anchor() {}",
                        "new_string": "pub fn anchor() {}\n\nfn helper() {\n    todo!();\n}"
                    }
                ]
            }),
            &ctx,
        )
        .await
        .expect("a new symbol that parses must be applied in a batch");

    let after = std::fs::read_to_string(&path).unwrap();
    assert!(after.contains("fn helper()"), "got: {after:?}");
}

#[tokio::test]
async fn single_edit_applies_new_symbol_introduction_via_new_string() {
    // BUG-050 shape in single-edit mode: a new fn introduced through new_string while old_string
    // is a benign single-line literal. The result parses, so it is applied.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "pub const VERSION: &str = \"1\";\n").unwrap();

    EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "pub const VERSION: &str = \"1\";",
                "new_string": "pub const VERSION: &str = \"1\";\n\nfn helper() {\n    todo!();\n}"
            }),
            &ctx,
        )
        .await
        .expect("a new symbol that parses must be applied");

    let after = std::fs::read_to_string(&path).unwrap();
    assert!(after.contains("fn helper()"), "got: {after:?}");
}

#[tokio::test]
async fn singleline_new_string_with_fn_token_still_allowed() {
    // Negative regression: a single-line new_string that happens to contain
    // `fn ` (e.g. a comment edit) must NOT be blocked — only multi-line
    // new_string introducing a definition counts as structural.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "// renamed fn old to new\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "// renamed fn old to new",
                "new_string": "// renamed fn old to new (legacy)"
            }),
            &ctx,
        )
        .await;

    assert!(
        result.is_ok(),
        "single-line new_string with fn token should pass: {:?}",
        result.err()
    );
}

#[tokio::test]
async fn a_one_token_modifier_change_on_a_multiline_edit_is_applied() {
    // The original bug: a one-token modifier change (`struct Foo` -> `pub struct Foo`, analogous
    // to Kotlin `class X` -> `data class X`) was refused as structural, and the session escaped
    // to native Edit. It parses, so it is applied now and nothing needs an escape hatch.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("src/lib.rs");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "struct Foo {\n    x: i32,\n}\n").unwrap();

    EditFile
        .call(
            json!({
                "path": "src/lib.rs",
                "old_string": "struct Foo {\n    x: i32,\n}",
                "new_string": "pub struct Foo {\n    x: i32,\n}"
            }),
            &ctx,
        )
        .await
        .expect("a one-token modifier change that parses must be applied");

    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "pub struct Foo {\n    x: i32,\n}\n"
    );
}

// --- format_list_dir tests ---

#[test]
fn list_dir_basic() {
    let val = serde_json::json!({
        "entries": [
            "src/tools/ast.rs",
            "src/tools/config.rs",
            "src/tools/file.rs",
            "src/tools/git.rs",
            "src/tools/library.rs",
            "src/tools/memory.rs",
            "src/tools/mod.rs",
            "src/tools/output.rs",
            "src/tools/semantic.rs",
            "src/tools/symbol.rs",
            "src/tools/workflow.rs",
            "src/tools/user_format.rs"
        ]
    });
    let result = format_list_dir(&val);
    assert!(result.starts_with("src/tools — 12 entries"));
    assert!(result.contains("ast.rs"));
    assert!(result.contains("mod.rs"));
    assert!(result.contains("user_format.rs"));
    assert!(!result.contains("src/tools/ast.rs"));
}

#[test]
fn list_dir_with_overflow() {
    let val = serde_json::json!({
        "entries": ["src/a.rs", "src/b.rs"],
        "overflow": { "shown": 200, "total": 350, "hint": "Use a more specific path" }
    });
    let result = format_list_dir(&val);
    assert!(result.contains("2 entries"));
    assert!(result.contains("200 of 350"));
    assert!(result.contains("Use a more specific path"));
}

#[test]
fn list_dir_empty() {
    let val = serde_json::json!({ "entries": [] });
    assert_eq!(format_list_dir(&val), "(empty directory)");
}

#[test]
fn list_dir_no_common_prefix() {
    let val = serde_json::json!({
        "entries": ["Cargo.toml", "README.md", "src/"]
    });
    let result = format_list_dir(&val);
    assert!(result.starts_with(". — 3 entries"));
    assert!(result.contains("Cargo.toml"));
    assert!(result.contains("README.md"));
    assert!(result.contains("src/"));
}

#[test]
fn normalized_window_unique_on_indentation_diff() {
    let content = "fn a() {\n        let x = 1;\n        let y = 2;\n}\n";
    let old = "    let x = 1;\n    let y = 2;";
    let w = find_normalized_windows(content, old);
    assert_eq!(w.len(), 1);
    assert_eq!((w[0].start_line, w[0].end_line), (2, 3));
}

#[test]
fn normalized_window_zero_on_content_diff() {
    let content = "    let x = 1;\n";
    let old = "    let x = 2;";
    assert_eq!(find_normalized_windows(content, old).len(), 0);
}

#[test]
fn normalized_window_ambiguous_returns_all() {
    let content = "    log(x)\nmid\n        log(x)\n";
    let old = "log(x)";
    assert_eq!(find_normalized_windows(content, old).len(), 2);
}

#[test]
fn normalized_window_exact_aligned_multiline() {
    let content = "a\nb\nc\nd\n";
    let old = "b\nc";
    let w = find_normalized_windows(content, old);
    assert_eq!(w.len(), 1);
    assert_eq!((w[0].start_line, w[0].end_line), (2, 3));
}

#[test]
fn list_dir_recursive_deep_paths() {
    let val = serde_json::json!({
        "entries": [
            "src/lsp/client.rs",
            "src/lsp/ops.rs",
            "src/lsp/config.rs",
            "src/lsp/types.rs"
        ]
    });
    let result = format_list_dir(&val);
    assert!(result.starts_with("src/lsp — 4 entries"));
    assert!(result.contains("client.rs"));
    assert!(result.contains("ops.rs"));
}

#[test]
fn list_dir_single_entry() {
    let val = serde_json::json!({
        "entries": ["src/main.rs"]
    });
    let result = format_list_dir(&val);
    assert!(result.contains("1 entries"));
    assert!(result.contains("main.rs"));
}

#[test]
fn list_dir_directories_with_slash() {
    let val = serde_json::json!({
        "entries": ["src/tools/", "src/lsp/", "src/embed/"]
    });
    let result = format_list_dir(&val);
    assert!(result.contains("tools/"));
    assert!(result.contains("lsp/"));
    assert!(result.contains("embed/"));
}

#[test]
fn list_dir_missing_entries() {
    let val = serde_json::json!({});
    assert_eq!(format_list_dir(&val), "");
}

#[test]
fn list_dir_tree_mode_renders_indented() {
    let val = serde_json::json!({
        "entries": [
            "src/lsp/",
            "src/lsp/client.rs",
            "src/lsp/ops.rs",
            "src/tools/",
            "src/tools/file.rs",
            "src/main.rs"
        ]
    });
    let result = format_list_dir(&val);
    assert!(result.starts_with("src — 6 entries"));
    // Tree mode: entries on individual lines with indentation
    assert!(result.contains("  lsp/\n"));
    assert!(result.contains("    client.rs\n"));
    assert!(result.contains("    ops.rs\n"));
    assert!(result.contains("  tools/\n"));
    assert!(result.contains("    file.rs\n"));
    assert!(result.contains("  main.rs\n"));
    // No full paths
    assert!(!result.contains("src/lsp/client.rs"));
}

#[test]
fn list_dir_depth_capped_note() {
    let val = serde_json::json!({
        "entries": ["src/a.rs"],
        "depth_capped": 3
    });
    let result = format_list_dir(&val);
    assert!(result.contains("depth capped at 3"));
    assert!(result.contains("max_depth"));
}

#[test]
fn list_dir_no_depth_capped_note_when_absent() {
    let val = serde_json::json!({
        "entries": ["src/a.rs", "src/b.rs"]
    });
    let result = format_list_dir(&val);
    assert!(!result.contains("depth capped"));
}

// --- common_path_prefix tests ---

#[test]
fn prefix_empty_input() {
    assert_eq!(common_path_prefix(&[]), "");
}

#[test]
fn prefix_single_path() {
    assert_eq!(common_path_prefix(&["src/tools/mod.rs"]), "src/tools/");
}

#[test]
fn prefix_common_dir() {
    assert_eq!(
        common_path_prefix(&["src/tools/a.rs", "src/tools/b.rs"]),
        "src/tools/"
    );
}

#[test]
fn prefix_no_common() {
    assert_eq!(common_path_prefix(&["Cargo.toml", "README.md"]), "");
}

#[test]
fn prefix_partial_name_not_included() {
    assert_eq!(
        common_path_prefix(&["src/tools/a.rs", "src/tokens/b.rs"]),
        "src/"
    );
}

// --- format_grep tests ---

#[test]
fn search_simple_mode() {
    let val = serde_json::json!({
        "file_groups": [
            {
                "file": "src/tools/mod.rs",
                "count": 2,
                "items": [
                    { "line": 54, "content": "pub struct RecoverableError {" },
                    { "line": 60, "content": "    RecoverableError { error, hint }" }
                ]
            },
            {
                "file": "src/server.rs",
                "count": 1,
                "items": [
                    { "line": 230, "content": "RecoverableError => {" }
                ]
            }
        ],
        "total": 3,
        "files": 2
    });
    let result = format_grep(&val);
    assert!(result.contains("3 matches"), "got: {result}");
    assert!(result.contains("src/tools/mod.rs"), "got: {result}");
    assert!(result.contains("src/server.rs"), "got: {result}");
    assert!(
        result.contains("pub struct RecoverableError {"),
        "got: {result}"
    );
}

#[test]
fn search_context_mode() {
    let val = serde_json::json!({
        "matches": [
            {
                "file": "src/tools/mod.rs",
                "match_lines": [54],
                "start_line": 52,
                "content": "/// Soft error\npub struct RecoverableError {\n    pub error: String,"
            }
        ],
        "total": 1
    });
    let result = format_grep(&val);
    assert!(result.starts_with("1 match\n"));
    assert!(result.contains("src/tools/mod.rs (1)"));
    assert!(result.contains("   52- /// Soft error"));
    assert!(result.contains("   53- pub struct RecoverableError {"));
    assert!(result.contains("   54:     pub error: String,"));
}

#[test]
fn search_with_overflow() {
    let val = serde_json::json!({
        "matches": [
            { "file": "src/a.rs", "line": 1, "content": "match" }
        ],
        "total": 1,
        "overflow": { "shown": 50, "hint": "Showing first 50 matches (cap hit). Narrow with a more specific pattern." }
    });
    let result = format_grep(&val);
    assert!(result.contains("first 50"));
    assert!(result.contains("Narrow with a more specific pattern"));
}

#[test]
fn search_empty_matches() {
    let val = serde_json::json!({
        "matches": [],
        "total": 0
    });
    assert_eq!(format_grep(&val), "0 matches");
}

#[test]
fn search_single_match_singular() {
    let val = serde_json::json!({
        "file_groups": [
            {
                "file": "src/main.rs",
                "count": 1,
                "items": [
                    { "line": 1, "content": "fn main() {" }
                ]
            }
        ],
        "total": 1,
        "files": 1
    });
    let result = format_grep(&val);
    // Single-file: render_grouped emits the file header only, no global summary line.
    assert!(result.contains("src/main.rs"), "got: {result}");
    assert!(result.contains("fn main() {"), "got: {result}");
    assert!(!result.contains("matches"), "got: {result}");
}

#[test]
fn search_context_mode_multiple_files() {
    let val = serde_json::json!({
        "matches": [
            {
                "file": "src/a.rs",
                "match_lines": [10],
                "start_line": 9,
                "content": "// context\nfn foo() {"
            },
            {
                "file": "src/b.rs",
                "match_lines": [5],
                "start_line": 4,
                "content": "// other\nfn bar() {"
            }
        ],
        "total": 2
    });
    let result = format_grep(&val);
    assert!(result.contains("2 matches"));
    assert!(result.contains("src/a.rs (1)"));
    assert!(result.contains("src/b.rs (1)"));
    assert!(result.contains("    9- // context"));
    assert!(result.contains("   10: fn foo() {"));
    assert!(result.contains("    4- // other"));
    assert!(result.contains("    5: fn bar() {"));
}

#[test]
fn search_simple_alignment() {
    let val = serde_json::json!({
        "file_groups": [
            {
                "file": "a.rs",
                "count": 1,
                "items": [ { "line": 1, "content": "short" } ]
            },
            {
                "file": "very/long/path.rs",
                "count": 1,
                "items": [ { "line": 100, "content": "long" } ]
            }
        ],
        "total": 2,
        "files": 2
    });
    let result = format_grep(&val);
    assert!(result.contains("a.rs"), "got: {result}");
    assert!(result.contains("very/long/path.rs"), "got: {result}");
}

#[test]
fn search_missing_matches_key() {
    let val = serde_json::json!({});
    assert_eq!(format_grep(&val), "0 matches");
}

#[tokio::test]
async fn grep_identifier_pattern_adds_suggestion() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    // Fixture must NOT contain the pattern — suggestion fires only at zero matches (C5 gate).
    std::fs::write(dir.path().join("code.rs"), "pub struct Placeholder;\n").unwrap();

    let result = Grep
        .call(
            json!({ "pattern": "WriteMemory", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();

    let suggestion = result["suggestion"]
        .as_str()
        .expect("suggestion field missing");
    assert!(
        suggestion.contains("symbols(name='WriteMemory')"),
        "got: {suggestion}"
    );
    assert!(
        suggestion.contains("references(symbol='WriteMemory')"),
        "got: {suggestion}"
    );
    assert!(!suggestion.contains("call_graph"), "got: {suggestion}");
}

#[tokio::test]
async fn grep_regex_pattern_no_suggestion() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("code.rs"), "fn main() {}\n").unwrap();

    let result = Grep
        .call(
            json!({ "pattern": "fn.*main", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        result.get("suggestion").is_none(),
        "regex pattern should not add suggestion"
    );
}

#[tokio::test]
async fn grep_pipe_alternation_suggestion_uses_first_part() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    // Fixture must NOT contain the pattern — suggestion fires only at zero matches (C5 gate).
    std::fs::write(dir.path().join("code.rs"), "struct Placeholder;\n").unwrap();

    let result = Grep
        .call(
            json!({ "pattern": "WriteMemory|ReadMemory", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();

    let suggestion = result["suggestion"]
        .as_str()
        .expect("suggestion field missing");
    assert!(
        suggestion.contains("symbols(name='WriteMemory')"),
        "got: {suggestion}"
    );
}

// --- format_read_file tests ---

#[test]
fn read_file_content_mode_basic() {
    let val = serde_json::json!({
        "content": "fn main() {\n    println!(\"hello\");\n}\n",
        "total_lines": 3,
        "source": "project"
    });
    let result = format_read_file(&val);
    assert!(result.starts_with("3 lines\n"));
    assert!(result.contains("fn main() {\n    println!(\"hello\");\n}"));
    assert!(
        !result.contains("1| "),
        "line-number prefixes must be dropped; got: {result}"
    );
}

#[test]
fn read_file_content_mode_single_line() {
    let val = serde_json::json!({
        "content": "hello world",
        "total_lines": 1,
        "source": "project"
    });
    let result = format_read_file(&val);
    assert!(result.starts_with("1 line\n"));
    assert!(!result.starts_with("1 lines"));
    assert!(result.contains("hello world"));
    assert!(
        !result.contains("1| hello world"),
        "no line-number prefix; got: {result}"
    );
}

#[test]
fn read_file_content_with_overflow() {
    let val = serde_json::json!({
        "content": "line1\nline2\n",
        "total_lines": 500,
        "source": "project",
        "overflow": { "shown": 200, "total": 500, "hint": "File has 500 lines. Use start_line/end_line to read specific ranges" }
    });
    let result = format_read_file(&val);
    assert!(result.starts_with("500 lines\n"));
    assert!(result.contains("200 of 500"));
    assert!(result.contains("start_line/end_line"));
}

#[test]
fn read_file_empty_content() {
    let val = serde_json::json!({
        "content": "",
        "total_lines": 0,
        "source": "project"
    });
    let result = format_read_file(&val);
    assert_eq!(result, "0 lines");
}

#[test]
fn read_file_missing_content() {
    let val = serde_json::json!({});
    assert_eq!(format_read_file(&val), "");
}

#[test]
fn read_file_buffered_range_shows_hint() {
    // Auto-chunked response: has content + shown_lines + complete + next
    let val = serde_json::json!({
        "content": "line 0001 padding text\nline 0002 padding text\nline 0003 padding text",
        "file_id": "@file_abc123",
        "total_lines": 311,
        "shown_lines": [1, 3],
        "complete": false,
        "next": "read_file(\"@file_abc123\", start_line=4, end_line=6)"
    });
    let result = format_read_file(&val);
    assert!(
        result.contains("line 0001"),
        "should show content; got: {result}"
    );
    assert!(
        result.contains("3 of 311"),
        "should show progress; got: {result}"
    );
    assert!(
        result.contains("start_line=4"),
        "should show next command; got: {result}"
    );
}

#[test]
fn format_read_file_auto_chunked() {
    let val = serde_json::json!({
        "content": "line 0001 text\nline 0002 text\nline 0003 text",
        "total_lines": 300,
        "shown_lines": [1, 3],
        "complete": false,
        "file_id": "@file_abc123",
        "next": "read_file(\"@file_abc123\", start_line=4, end_line=6)"
    });
    let result = format_read_file(&val);
    assert!(
        result.contains("line 0001 text\nline 0002 text"),
        "should show raw content; got: {result}"
    );
    assert!(
        !result.contains("1| "),
        "line-number prefixes must be dropped; got: {result}"
    );
    assert!(
        result.contains("3 of 300"),
        "should show progress; got: {result}"
    );
    assert!(
        result.contains("start_line=4"),
        "should show next; got: {result}"
    );
    assert!(
        result.contains("@file_abc123"),
        "should show buffer ref; got: {result}"
    );
}

#[test]
fn format_read_file_auto_chunked_mid_file() {
    // Chunk from the middle of a file — content is shown raw, with NO per-line
    // number prefixes (the caller supplied the range).
    let val = serde_json::json!({
        "content": "middle content\nmore content",
        "total_lines": 300,
        "shown_lines": [50, 51],
        "complete": false,
        "next": "read_file(\"@file_abc\", start_line=52, end_line=53)"
    });
    let result = format_read_file(&val);
    assert!(
        result.contains("middle content\nmore content"),
        "should show raw content; got: {result}"
    );
    assert!(
        !result.contains("50|") && !result.contains("51|"),
        "line-number prefixes must be dropped; got: {result}"
    );
    assert!(
        result.contains("start_line=52"),
        "should still show next hint; got: {result}"
    );
}

#[test]
fn format_read_file_auto_chunked_complete() {
    let val = serde_json::json!({
        "content": "line 1\nline 2",
        "total_lines": 2,
        "shown_lines": [1, 2],
        "complete": true,
    });
    let result = format_read_file(&val);
    assert!(
        result.contains("line 1"),
        "should show content; got: {result}"
    );
    assert!(
        !result.contains("Next:"),
        "should not show next for complete reads; got: {result}"
    );
}

#[test]
fn read_file_source_summary() {
    let val = serde_json::json!({
        "type": "source",
        "line_count": 500,
        "symbols": [
            { "name": "OutputGuard", "kind": "Struct", "line": 35 },
            { "name": "cap_items", "kind": "Function", "line": 55 }
        ],
        "file_id": "@file_abc123",
        "hint": "Full file stored as @file_abc123. Query with: run_command(\"grep/sed/awk @file_abc123\")"
    });
    let result = format_read_file(&val);
    assert!(result.starts_with("500 lines\n"));
    assert!(result.contains("Symbols:"));
    assert!(result.contains("Struct"));
    assert!(result.contains("OutputGuard"));
    assert!(result.contains("L35"));
    assert!(result.contains("Function"));
    assert!(result.contains("cap_items"));
    assert!(result.contains("L55"));
    assert!(result.contains("Buffer: @file_abc123"));
    assert!(result.contains("Full file stored as @file_abc123"));
}

#[test]
fn read_file_markdown_summary() {
    let val = serde_json::json!({
        "type": "markdown",
        "line_count": 200,
        "headings": [
            {"heading": "# Title", "level": 1, "line": 1, "end_line": 200},
            {"heading": "## Section 1", "level": 2, "line": 5, "end_line": 100},
            {"heading": "## Section 2", "level": 2, "line": 101, "end_line": 200}
        ],
        "file_id": "@file_xyz",
        "hint": "Full file stored as @file_xyz."
    });
    let result = format_read_file(&val);
    assert!(result.starts_with("200 lines (Markdown)\n"));
    assert!(result.contains("Headings:"));
    assert!(result.contains("# Title  L1-200"));
    assert!(result.contains("## Section 1  L5-100"));
    assert!(result.contains("## Section 2  L101-200"));
    assert!(result.contains("Buffer: @file_xyz"));
}

#[test]
fn read_file_config_summary() {
    let val = serde_json::json!({
        "type": "config",
        "line_count": 50,
        "preview": "[package]\nname = \"codescout\"\nversion = \"0.1.0\"",
        "file_id": "@file_cfg",
        "hint": "Full file stored as @file_cfg."
    });
    let result = format_read_file(&val);
    assert!(result.starts_with("50 lines (Config)\n"));
    assert!(result.contains("Preview:"));
    assert!(result.contains("[package]"));
    assert!(result.contains("name = \"codescout\""));
    assert!(result.contains("Buffer: @file_cfg"));
}

#[test]
fn read_file_generic_summary() {
    let val = serde_json::json!({
        "type": "generic",
        "line_count": 300,
        "head": "first line\nsecond line",
        "tail": "last line",
        "file_id": "@file_gen",
        "hint": "Full file stored as @file_gen."
    });
    let result = format_read_file(&val);
    assert!(result.starts_with("300 lines\n"));
    assert!(result.contains("Head:"));
    assert!(result.contains("first line"));
    assert!(result.contains("second line"));
    assert!(result.contains("Tail:"));
    assert!(result.contains("last line"));
    assert!(result.contains("Buffer: @file_gen"));
}

#[test]
fn read_file_source_summary_empty_symbols() {
    let val = serde_json::json!({
        "type": "source",
        "line_count": 100,
        "symbols": [],
        "file_id": "@file_empty",
        "hint": "Full file stored as @file_empty."
    });
    let result = format_read_file(&val);
    assert!(result.starts_with("100 lines\n"));
    assert!(!result.contains("Symbols:"));
    assert!(result.contains("Buffer: @file_empty"));
}

#[test]
fn read_file_lineno_alignment() {
    // Line numbers were removed from read_file output (caller-supplied ranges make
    // them redundant). Content is shown raw, with NO `N| ` prefixes.
    let content = (1..=12)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let val = serde_json::json!({
        "content": content,
        "total_lines": 12,
        "source": "project"
    });
    let result = format_read_file(&val);
    assert!(result.contains("line 1\nline 2"));
    assert!(result.contains("line 12"));
    assert!(
        !result.contains(" 1| ") && !result.contains("10| "),
        "line-number prefixes must be dropped; got: {result}"
    );
}

#[test]
fn read_file_source_summary_symbol_alignment() {
    let val = serde_json::json!({
        "type": "source",
        "line_count": 200,
        "symbols": [
            { "name": "Foo", "kind": "Struct", "line": 10 },
            { "name": "bar_function", "kind": "Function", "line": 50 }
        ],
        "file_id": "@file_align",
        "hint": "test"
    });
    let result = format_read_file(&val);
    assert!(result.contains("Struct  "));
    assert!(result.contains("Function"));
}

#[test]
fn read_file_markdown_empty_headings() {
    let val = serde_json::json!({
        "type": "markdown",
        "line_count": 50,
        "headings": [],
        "file_id": "@file_md",
        "hint": "test"
    });
    let result = format_read_file(&val);
    assert!(result.starts_with("50 lines (Markdown)\n"));
    assert!(!result.contains("Headings:"));
    assert!(result.contains("Buffer: @file_md"));
}

#[tokio::test]
async fn read_file_string_start_end_line_parsed_as_numbers() {
    // Bug A regression: start_line/end_line sent as strings must be parsed.
    let dir = tempdir().unwrap();
    let file = dir.path().join("test.txt");
    std::fs::write(
        &file,
        "line1
line2
line3
line4
line5",
    )
    .unwrap();
    let ctx = test_ctx().await;
    let result = ReadFile
        .call(
            json!({
                "path": file.to_str().unwrap(),
                "start_line": "2",
                "end_line": "4"
            }),
            &ctx,
        )
        .await
        .unwrap();
    let content = result["content"].as_str().unwrap();
    assert_eq!(
        content,
        "line2
line3
line4"
    );
}

#[tokio::test]
async fn read_file_large_content_returns_file_id_not_inline() {
    // Bug B regression: files exceeding MAX_INLINE_TOKENS must return
    // a @file_* ref so start_line/end_line navigation works on the plain text,
    // not on a @tool_* JSON envelope.
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
        .await
        .unwrap();
    let ctx = ToolContext {
        agent,
        lsp: std::sync::Arc::new(crate::lsp::LspManager::new()),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let file = dir.path().join("big.txt");
    // Create a file > 10 KB (exceeds MAX_INLINE_TOKENS)
    let line = "x".repeat(100);
    let lines: Vec<&str> = std::iter::repeat_n(line.as_str(), 120).collect();
    std::fs::write(
        &file,
        lines.join(
            "
",
        ),
    )
    .unwrap();

    let result = ReadFile
        .call(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    // Must have file_id (not inline content)
    assert!(
        result["file_id"].as_str().is_some(),
        "large file should return file_id, got: {}",
        serde_json::to_string_pretty(&result).unwrap()
    );
    assert!(
        result["content"].is_null(),
        "should NOT have inline content"
    );
}

/// A buffered full read must say it is incomplete, name the handle that recovers the
/// rest, and keep both above the compaction cut.
///
/// Before this, the `exceeds_inline_limit` branch returned an outline plus `file_id` and
/// nothing else: no `complete: false`, no shown-vs-total, no hint. The renderer printed
/// `line_count` as a bare `"1505 lines"` header — indistinguishable from a complete read.
/// Thirteen lines below it in the same function, the *milder* overflow case built a full
/// `OverflowInfo` with a tailored hint, so this was a local omission rather than a design
/// choice.
///
/// The fixture is a source file with 400 symbols on purpose. The outline is what pushed
/// the tail-placed `Buffer:` line past `truncate_compact`'s cut, so the one response that
/// most needed to hand back a handle was the one that lost it.
///
/// See `docs/issues/archive/2026-08-15-read-file-buffered-summary-has-no-incompleteness-signal.md`
/// and `docs/issues/archive/2026-08-15-truncate-compact-tail-cut-destroys-overflow-signal.md`,
/// whose fix note called this sequencing out.
#[tokio::test]
async fn read_file_buffered_summary_says_it_is_incomplete_and_survives_the_cut() {
    use crate::tools::core::types::truncate_compact;
    use crate::tools::{COMPACT_SUMMARY_HARD_MAX_BYTES, COMPACT_SUMMARY_MAX_BYTES};

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
        .await
        .unwrap();
    let ctx = ToolContext {
        agent,
        lsp: std::sync::Arc::new(crate::lsp::LspManager::new()),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let file = dir.path().join("big.rs");
    let src: String = (0..400)
        .map(|i| format!("pub fn generated_function_number_{i}() -> usize {{ {i} }}\n"))
        .collect();
    std::fs::write(&file, &src).unwrap();

    let result = ReadFile
        .call(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    let file_id = result["file_id"]
        .as_str()
        .expect("a file this size must buffer")
        .to_string();
    assert_eq!(
        result["complete"],
        json!(false),
        "an outline is not the file — the response must say so: {result}"
    );
    let hint = result["overflow"]["hint"]
        .as_str()
        .expect("the buffered branch must carry an overflow hint");
    assert!(
        hint.contains(&file_id),
        "the hint must name the handle that recovers the content, or it is advice the \
         reader cannot act on: {hint}"
    );

    // The signal is worthless if compaction eats it — this is the half the sibling bug
    // is about, and the reason the note is emitted at the head.
    let rendered = ReadFile
        .format_compact(&result)
        .expect("a summary has a compact form");
    assert!(
        rendered.len() > COMPACT_SUMMARY_HARD_MAX_BYTES,
        "the 400-symbol outline must exceed the hard cap or this proves nothing — got {} bytes",
        rendered.len()
    );
    let cut = truncate_compact(
        &rendered,
        COMPACT_SUMMARY_MAX_BYTES,
        COMPACT_SUMMARY_HARD_MAX_BYTES,
    );
    assert!(
        cut.contains(&file_id),
        "the buffer handle must survive the cut — without it the reader cannot recover \
         anything. Cut summary:\n{cut}"
    );
    assert!(
        cut.contains("Outline only"),
        "the incompleteness statement must survive the cut. Cut summary:\n{cut}"
    );
}

#[tokio::test]
async fn read_file_small_fat_file_returns_content_inline() {
    // Regression: a 10-line JSONL file with ~600 bytes/line (~6KB total,
    // ~1500 tokens) must return content inline, not just a file_id.
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("data.jsonl");
    let line = format!(
        "{{\"id\":1,\"data\":\"{}\"}}\n",
        "x".repeat(550) // ~570 bytes per line
    );
    let content: String = line.as_str().repeat(10);
    assert!(
        content.len() > 5_000,
        "test file must exceed old 5KB threshold"
    );
    assert!(
        content.len() / 4 <= crate::tools::MAX_INLINE_TOKENS,
        "test file must be under new token threshold"
    );
    std::fs::write(&file, &content).unwrap();

    let result = ReadFile
        .call(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    assert!(
        result.get("content").is_some(),
        "small file should have inline content; got: {}",
        serde_json::to_string_pretty(&result).unwrap()
    );
    assert!(
        result.get("file_id").is_none(),
        "small file should NOT be buffered; got: {}",
        serde_json::to_string_pretty(&result).unwrap()
    );
}

#[tokio::test]
async fn read_file_large_token_count_is_buffered() {
    // A file exceeding MAX_INLINE_TOKENS (~2500 tokens, ~10KB) must still
    // be buffered with a structural summary.
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("big.py");
    // 150 lines × 100 bytes = 15KB ≈ 3750 tokens → exceeds limit
    let line = format!("# {}\n", "x".repeat(95));
    let content: String = line.as_str().repeat(150);
    assert!(
        content.len() / 4 > crate::tools::MAX_INLINE_TOKENS,
        "test file must exceed token threshold"
    );
    std::fs::write(&file, &content).unwrap();

    let result = ReadFile
        .call(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    assert!(
        result.get("file_id").is_some(),
        "large file should be buffered; got: {}",
        serde_json::to_string_pretty(&result).unwrap()
    );
}

#[tokio::test]
async fn edit_file_batch_mixed_structural_and_safe_edits_are_both_applied() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("app.py");
    std::fs::write(
        &path,
        "MARKER = 'old'\n\ndef greet():\n    print('hello')\n",
    )
    .unwrap();

    EditFile
        .call(
            json!({
                "path": "app.py",
                "edits": [
                    { "old_string": "MARKER = 'old'", "new_string": "MARKER = 'new'" },
                    {
                        // Rename = changed def line = structural under the diff-aware classifier.
                        "old_string": "def greet():\n    print('hello')",
                        "new_string": "def hello():\n    print('hello')",
                    },
                ]
            }),
            &ctx,
        )
        .await
        .expect("a mixed batch that parses must be applied as a whole");

    let body = std::fs::read_to_string(&path).unwrap();
    assert_eq!(body, "MARKER = 'new'\n\ndef hello():\n    print('hello')\n");
}

#[tokio::test]
async fn edit_file_batch_all_safe_passes_through() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("app.py");
    std::fs::write(&path, "alpha bravo charlie\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": "app.py",
                "edits": [
                    { "old_string": "alpha", "new_string": "ALPHA" },
                    { "old_string": "bravo", "new_string": "BRAVO" },
                ]
            }),
            &ctx,
        )
        .await;

    assert!(result.is_ok(), "all-safe batch must pass: {result:?}");
    let body = std::fs::read_to_string(&path).unwrap();
    assert_eq!(body, "ALPHA BRAVO charlie\n");
}

#[tokio::test]
async fn normalized_apply_aborts_on_introduced_syntax_error() {
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("a.rs");
    let original = "fn a() {\n\t\tlet x = 1;\n}\n"; // valid Rust, tab-indented
    std::fs::write(&f, original).unwrap();
    // relaxed match on the body line, but new_string injects unbalanced braces → parse breaks
    let result = EditFile
        .call(
            json!({
                "path": f.to_str().unwrap(),
                "old_string": "    let x = 1;",
                "new_string": "    let x = 1; {{{"
            }),
            &ctx,
        )
        .await;
    assert!(
        result.is_err(),
        "relaxed edit that introduces syntax errors must be rejected"
    );
    assert_eq!(
        std::fs::read_to_string(&f).unwrap(),
        original,
        "file must be unchanged"
    );
}

#[tokio::test]
async fn normalized_apply_allowed_when_file_already_broken() {
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("a.rs");
    // already broken (missing closing brace); relaxed edit adds NO new errors → should apply
    std::fs::write(&f, "fn a() {\n\t\tlet x = 1;\n").unwrap();
    let result = EditFile
        .call(
            json!({
                "path": f.to_str().unwrap(),
                "old_string": "    let x = 1;",
                "new_string": "    let x = 2;"
            }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(result["applied_via"], "whitespace-normalized match");
    assert!(std::fs::read_to_string(&f).unwrap().contains("let x = 2;"));
}

#[tokio::test]
async fn edit_file_outside_project_returns_pending_ack() {
    let (_dir, ctx) = project_ctx().await;
    let result = EditFile
        .call(
            json!({
                "path": "/var/outside_ce_ef/x.txt",
                "old_string": "a",
                "new_string": "b"
            }),
            &ctx,
        )
        .await
        .expect("out-of-scope edit should return Ok(pending_ack)");
    let handle = result["pending_ack"].as_str().expect("pending_ack handle");
    assert!(handle.starts_with("@ack_"), "got: {result}");
    let stored = ctx.output_buffer.get_pending_write(handle).unwrap();
    assert_eq!(stored.tool_name, "edit_file");
    assert_eq!(stored.input["new_string"], json!("b"));
}

/// A missing target must name itself, and must say the ack handle is not the problem.
///
/// `docs/issues/archive/2026-08-08-edit-file-out-of-project-ack-handle-unresolvable.md`
/// concluded the `@ack_*` mechanism was broken from a bare
/// `No such file or directory (os error 2)`. Measured 2026-08-14, the mechanism works in
/// both call shapes and the ENOENT was the target file — but the error named nothing, so
/// the wrong conclusion was the reasonable one. This pins the message that makes the
/// right conclusion available instead.
#[test]
fn a_missing_edit_target_names_the_path_and_absolves_the_ack_handle() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nested").join("absent.toml");

    let err =
        super::read_edit_target(&missing, "missing.txt").expect_err("a missing file must error");
    let msg = err.to_string();

    assert!(
        msg.contains("absent.toml"),
        "the error must name the file it could not read; got: {msg}"
    );
    assert!(
        err.downcast_ref::<crate::error::RecoverableError>()
            .is_some(),
        "a missing path is caller-fixable, so it belongs in RecoverableError; got: {msg}"
    );
    assert!(
        msg.contains("@ack_"),
        "the hint must state the handle resolved correctly — that is the misreading this \
         message exists to prevent; got: {msg}"
    );
}

/// An edit target that is missing but has a neighbour (a file that became a directory) names the
/// neighbour, as `read_file` does: one call corrects the path.
#[test]
fn a_missing_edit_target_names_the_neighbour_that_exists() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("run_command")).unwrap();
    let missing = dir.path().join("run_command.rs");

    let err =
        super::read_edit_target(&missing, "run_command.rs").expect_err("a missing file must error");
    let rec = err
        .downcast_ref::<crate::error::RecoverableError>()
        .expect("recoverable");
    let text = format!("{rec:?}");

    assert!(
        text.contains("run_command/"),
        "the hint must name the directory that exists; got: {text}"
    );
}

/// A read failure that is NOT a missing file keeps its own cause and still names the
/// path. Guards against collapsing every io error into "no file here".
#[test]
fn a_non_enoent_read_failure_is_not_reported_as_a_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    // A directory is not a file: read_to_string fails with IsADirectory, not NotFound.
    let err =
        super::read_edit_target(dir.path(), "some-dir").expect_err("reading a dir must error");
    let msg = err.to_string();

    assert!(
        msg.contains(&dir.path().display().to_string()),
        "non-ENOENT failures must name the path too; got: {msg}"
    );
    assert!(
        !msg.contains("no file to edit at"),
        "an IsADirectory error must not be relabelled as a missing file; got: {msg}"
    );
}

/// docs/trackers/codescout-usage-frictions.md U-59, the batch half: the single-edit path warns when an
/// edit introduces a parse error, but the `edits[]` branch applied every edit in memory, wrote once and
/// answered a bare `"ok"`, so the same breakage went unreported. The write still happens: this is a
/// warn-don't-refuse site.
#[tokio::test]
async fn a_batch_that_breaks_a_bash_file_that_parsed_warns_and_still_writes() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("run.sh");
    std::fs::write(&path, "x=1\necho \"$x\"\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "edits": [
                    { "old_string": "x=1", "new_string": "if [ 1 -eq 1 ]; then" },
                    { "old_string": "echo \"$x\"", "new_string": "echo done" }
                ]
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(result["status"], "ok", "the warning is non-fatal: {result}");
    assert!(
        result["warning"]
            .as_str()
            .is_some_and(|w| w.contains("syntax")),
        "a batch that opens an `if` and never closes it must warn, got: {result}"
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "if [ 1 -eq 1 ]; then\necho done\n",
        "the batch is written even when it warns"
    );
}

#[tokio::test]
async fn a_batch_on_a_file_tree_sitter_already_cannot_parse_stays_silent() {
    // Guard for the opposite direction, the same fixture as the single-edit test: without the
    // "before" comparison a batch would warn on every edit to such a script.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("pool.sh");
    let pre = concat!(
        "slot_stamp_older_than() {\n",
        "    case \"$2\" in ''|*[!0-9]*) return 1 ;; esac\n",
        "    [ \"$((10#$2))\" -gt 0 ] || return 1\n",
        "}\n",
        "marker=1\n",
        "other=1\n",
    );
    assert!(
        crate::ast::has_syntax_errors(pre, "bash"),
        "fixture is no longer tree-sitter-invisible; pick a new one"
    );
    std::fs::write(&path, pre).unwrap();

    let result = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "edits": [
                    { "old_string": "marker=1", "new_string": "marker=2" },
                    { "old_string": "other=1", "new_string": "other=2" }
                ]
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        result["warning"].is_null(),
        "a batch that adds no parse error to an already unparseable file must not warn: {result}"
    );
}

#[tokio::test]
async fn a_batch_warning_keeps_the_replaced_counts_of_its_replace_all_edits() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("run.sh");
    std::fs::write(&path, "x=1\necho \"$x\"\necho \"$x\"\n").unwrap();

    let result = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "edits": [
                    { "old_string": "echo \"$x\"", "new_string": "echo ok", "replace_all": true },
                    { "old_string": "x=1", "new_string": "if [ 1 -eq 1 ]; then" }
                ]
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(
        result["replaced"],
        json!([2, 1]),
        "the counts of each edit stay in the answer: {result}"
    );
    assert!(
        result["warning"]
            .as_str()
            .is_some_and(|w| w.contains("syntax")),
        "and the warning rides with them: {result}"
    );
}

// ── CAP-18: the answer names the post-write lines and the checks that passed ─────────────

#[tokio::test]
async fn edit_file_answer_names_post_write_lines_and_syntax() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("a.rs");
    std::fs::write(&path, "fn a() {\n    1;\n}\n").unwrap();

    let out = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "old_string": "    1;\n",
                "new_string": "    1;\n    2;\n    3;\n"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(out["status"], "ok");
    assert_eq!(out["lines"], json!(["3-4"]), "{out}");
    assert_eq!(out["checked"], json!(["syntax"]), "{out}");
}

#[tokio::test]
async fn edit_file_on_text_without_a_parser_checks_nothing() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("notes.txt");
    std::fs::write(&path, "a\nb\nc\n").unwrap();

    let out = EditFile
        .call(
            json!({"path": path.to_str().unwrap(), "old_string": "b", "new_string": "B"}),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(out["lines"], json!(["2-2"]), "{out}");
    assert_eq!(out["checked"], json!([]), "{out}");
}

#[tokio::test]
async fn edit_file_syntax_warning_is_not_listed_as_checked() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("a.rs");
    std::fs::write(&path, "fn a() {\n    1;\n}\n").unwrap();

    let out = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "old_string": "    1;",
                "new_string": "    1; let x = (;"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert!(out["warning"].is_string(), "the edit must warn: {out}");
    assert_eq!(out["checked"], json!([]), "{out}");
}

#[tokio::test]
async fn edit_file_replace_all_over_twelve_sites_is_capped() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("many.txt");
    std::fs::write(&path, "x\ny\n".repeat(12)).unwrap();

    let out = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "old_string": "x",
                "new_string": "z",
                "replace_all": true
            }),
            &ctx,
        )
        .await
        .unwrap();

    let lines = out["lines"].as_array().expect("lines is an array");
    assert_eq!(lines.len(), 11, "{out}");
    assert_eq!(lines[10], "+2 more", "{out}");
    assert_eq!(out["replaced"], json!(12), "{out}");
}

#[tokio::test]
async fn edit_file_batch_names_each_edited_place() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("b.rs");
    std::fs::write(&path, "// one\nfn a() {\n    1;\n    2;\n    3;\n}\n").unwrap();

    let out = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "edits": [
                    {"old_string": "// one", "new_string": "// uno"},
                    {"old_string": "    3;", "new_string": "    4;"}
                ]
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(out["status"], "ok");
    assert_eq!(out["lines"], json!(["1-1", "5-5"]), "{out}");
    assert_eq!(out["checked"], json!(["syntax"]), "{out}");
}

#[tokio::test]
async fn edit_file_identical_replacement_names_no_lines() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("same.txt");
    std::fs::write(&path, "a\nb\n").unwrap();

    let out = EditFile
        .call(
            json!({"path": path.to_str().unwrap(), "old_string": "b", "new_string": "b"}),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(out["lines"], json!([]), "{out}");
}

#[tokio::test]
async fn edit_file_append_names_the_appended_lines() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("tail.txt");
    std::fs::write(&path, "a\nb\nc\n").unwrap();

    let out = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "insert": "append",
                "new_string": "d\ne\n"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(out["status"], "ok");
    assert_eq!(out["lines"], json!(["4-5"]), "{out}");
    assert_eq!(out["checked"], json!([]), "{out}");
}

#[tokio::test]
async fn markdown_heading_edit_names_lines_and_checks_nothing() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("doc.md");
    std::fs::write(&path, "## A\nx\n\n## B\ny\n").unwrap();

    let out = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "heading": "## B",
                "action": "replace",
                "body": "z"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(out["status"], "ok", "{out}");
    let written = std::fs::read_to_string(&path).unwrap();
    assert_eq!(written, "## A\nx\n\n## B\n\nz\n", "{out}");
    assert_eq!(out["lines"], json!(["5-6"]), "{out}");
    assert_eq!(out["checked"], json!([]), "{out}");
}

#[tokio::test]
async fn edit_file_on_markdown_checks_nothing() {
    // `detect_language` knows markdown, tree-sitter has no grammar for it: nothing was parsed.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("notes.md");
    std::fs::write(&path, "# T\nold\n").unwrap();

    let out = EditFile
        .call(
            json!({"path": path.to_str().unwrap(), "old_string": "old", "new_string": "new"}),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(out["checked"], json!([]), "{out}");
}

#[tokio::test]
async fn edit_file_batch_on_a_language_without_a_grammar_checks_nothing() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("a.c");
    std::fs::write(&path, "int f(void) {\n    return 1;\n}\n").unwrap();

    let out = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "edits": [{"old_string": "return 1;", "new_string": "return (;"}]
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(out["checked"], json!([]), "{out}");
}

#[tokio::test]
async fn edit_file_on_an_already_broken_file_does_not_list_syntax() {
    // The guards ask "parsed before, does not parse after"; a file that never parsed passes them
    // whatever the edit does, so `syntax` would say nothing about this edit.
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("broken.rs");
    std::fs::write(&path, "fn a() {\n    let x = (;\n}\n").unwrap();

    let out = EditFile
        .call(
            json!({
                "path": path.to_str().unwrap(),
                "old_string": "    let x = (;",
                "new_string": "    let x = (;\n    let y = [;"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(out["checked"], json!([]), "{out}");
}

#[test]
fn the_three_content_writers_ask_for_the_write_answers_guide() {
    use crate::tools::symbol::EditCode;
    let none = json!({});
    assert_eq!(EditFile.relevant_guide_topic(&none), Some("write-answers"));
    assert_eq!(
        CreateFile.relevant_guide_topic(&none),
        Some("write-answers")
    );
    assert_eq!(EditCode.relevant_guide_topic(&none), Some("write-answers"));
    assert!(crate::prompts::topic_body("write-answers").is_some());
}

// ── EditFile: batch edits[] runs the same recovery ladder as a single edit ──
// Bug 2026-12-16-edit-file-batch-edits-matches-exactly-only-none-of-the: the batch loop matched
// byte for byte only, and batches failed 3.5 times as often as single edits.

#[tokio::test]
async fn a_batch_edit_applies_an_indentation_only_miss_on_a_rust_file() {
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("a.rs");
    std::fs::write(&f, "fn a() {\n\t\tlet x = 1;\n\t\tlet y = 2;\n}\n").unwrap();
    let result = EditFile
        .call(
            json!({"path": f.to_str().unwrap(),
                   "edits": [{"old_string": "let y = 2;", "new_string": "let y = 3;"},
                             {"old_string": "    let x = 1;", "new_string": "    let x = 42;"}]}),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&f).unwrap(),
        "fn a() {\n\t\tlet x = 42;\n\t\tlet y = 3;\n}\n"
    );
    assert_eq!(result["status"], "ok", "{result}");
    assert_eq!(result["recovered"][0]["edit"], 1, "{result}");
    assert_eq!(
        result["recovered"][0]["applied_via"], "whitespace-normalized match",
        "{result}"
    );
}

#[tokio::test]
async fn a_batch_edit_leaves_an_exact_batch_answer_unchanged() {
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("a.txt");
    std::fs::write(&f, "one\ntwo\n").unwrap();
    let result = EditFile
        .call(
            json!({"path": f.to_str().unwrap(),
                   "edits": [{"old_string": "one", "new_string": "1"}]}),
            &ctx,
        )
        .await
        .unwrap();
    assert!(result.get("recovered").is_none(), "{result}");
}

#[tokio::test]
async fn a_batch_indentation_miss_is_still_a_miss_on_a_python_file() {
    // Indentation is semantic in Python: the single path refuses the whitespace-normalized
    // match there, and a batch must refuse it too, with nothing written.
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("a.py");
    let original = "def f():\n    if x:\n        y = 1\n";
    std::fs::write(&f, original).unwrap();
    let err = EditFile
        .call(
            json!({"path": f.to_str().unwrap(),
                   "edits": [{"old_string": "          y = 1", "new_string": "          y = 2"}]}),
            &ctx,
        )
        .await
        .expect_err("a Python indentation miss is refused in batch mode");
    let msg = format!("{err:#}");
    assert!(msg.contains("edit[0]: old_string not found in"), "{msg}");
    assert!(msg.contains("Batch aborted"), "{msg}");
    assert_eq!(std::fs::read_to_string(&f).unwrap(), original);
}

#[tokio::test]
async fn a_batch_edit_that_matches_two_windows_after_normalization_writes_nothing() {
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("a.rs");
    let original = "fn a() {\n\t\tlet x = 1;\n}\nfn b() {\n\t\tlet x = 1;\n}\n";
    std::fs::write(&f, original).unwrap();
    let err = EditFile
        .call(
            json!({"path": f.to_str().unwrap(),
                   "edits": [{"old_string": "    let x = 1;", "new_string": "    let x = 2;"}]}),
            &ctx,
        )
        .await
        .expect_err("two normalized windows are ambiguous");
    let msg = format!("{err:#}");
    assert!(
        msg.contains("edit[0]: old_string matches 2 regions after whitespace normalization"),
        "{msg}"
    );
    assert!(msg.contains("Batch aborted"), "{msg}");
    assert_eq!(std::fs::read_to_string(&f).unwrap(), original);
}

#[tokio::test]
async fn a_batch_recovered_edit_that_breaks_the_parse_writes_nothing() {
    let (dir, ctx) = project_ctx().await;
    let f = dir.path().join("a.rs");
    let original = "fn a() {\n\t\tlet x = 1;\n}\n";
    std::fs::write(&f, original).unwrap();
    let err = EditFile
        .call(
            json!({"path": f.to_str().unwrap(),
                   "edits": [{"old_string": "    let x = 1;", "new_string": "    let x = 1; }}"}]}),
            &ctx,
        )
        .await
        .expect_err("a recovered edit that introduces a parse error is not written");
    let msg = format!("{err:#}");
    assert!(msg.contains("edit[0]"), "{msg}");
    assert!(msg.contains("syntax"), "{msg}");
    assert_eq!(std::fs::read_to_string(&f).unwrap(), original);
}

/// Each tier of the ladder gives the same file from a single edit and from a one-item batch.
/// The batch has its own copy of the ladder order, so a tier added to one path and not the other
/// fails here.
#[tokio::test]
async fn a_batch_and_a_single_edit_recover_each_tier_to_the_same_file() {
    let cases: [(&str, &str, &str, &str, &str); 3] = [
        (
            "a.rs",
            "fn a() {\n\t\tlet x = 1;\n}\n",
            "    let x = 1;",
            "    let x = 42;",
            "whitespace-normalized match",
        ),
        (
            "b.rs",
            "fn a() {\n    let x = 1;\n}\n",
            "    let x = 1;\\n}",
            "    let x = 2;\\n}",
            "escape-decoded match",
        ),
        (
            "c.py",
            "def f():\r\n    x = 1\r\n    return x\r\n",
            "    x = 1\n    return x",
            "    x = 42\n    return x",
            "crlf-tolerant match",
        ),
    ];
    for (name, content, old, new, via) in cases {
        let (dir, ctx) = project_ctx().await;
        let single = dir.path().join(format!("single-{name}"));
        let batch = dir.path().join(format!("batch-{name}"));
        std::fs::write(&single, content).unwrap();
        std::fs::write(&batch, content).unwrap();
        let s = EditFile
            .call(
                json!({"path": single.to_str().unwrap(), "old_string": old, "new_string": new}),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(s["applied_via"], via, "single {name}: {s}");
        let b = EditFile
            .call(
                json!({"path": batch.to_str().unwrap(),
                       "edits": [{"old_string": old, "new_string": new}]}),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("batch {name} must recover like a single edit: {e:#}"));
        assert_eq!(b["recovered"][0]["applied_via"], via, "batch {name}: {b}");
        assert_eq!(
            std::fs::read_to_string(&batch).unwrap(),
            std::fs::read_to_string(&single).unwrap(),
            "{name}: the batch and the single edit must write the same file"
        );
    }
}
