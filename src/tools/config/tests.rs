use super::*;
use crate::agent::Agent;

use std::sync::Arc;
use tempfile::tempdir;

fn lsp() -> Arc<dyn crate::lsp::LspProvider> {
    crate::lsp::LspManager::new_arc()
}

#[test]
fn workspace_is_write_depends_on_action() {
    // `Workspace::call` dispatches "activate" to `ActivateProject`, which persists
    // `.codescout/libraries.json` via `auto_register_deps` — a real write the
    // cross-process write lock must cover. `status`/`list_projects` are pure reads
    // and must NOT be forced through the lock, or every read serialises behind it.
    assert!(
        Workspace.is_write(&json!({ "action": "activate", "path": "/tmp/x" })),
        "activate persists libraries.json and must take the write lock"
    );
    assert!(
        !Workspace.is_write(&json!({ "action": "status" })),
        "status is a pure read and must not be forced through the write lock"
    );
    assert!(
        !Workspace.is_write(&json!({ "action": "list_projects" })),
        "list_projects is a pure read and must not be forced through the write lock"
    );
    assert!(
        !Workspace.is_write(&json!({})),
        "no action at all must not be classified as a write"
    );
}

#[tokio::test]
async fn activate_and_get_config() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // No project initially
    assert!(ProjectStatus.call(json!({}), &ctx).await.is_err());

    // Activate
    let result = ActivateProject
        .call(
            json!({
                "path": dir.path().to_str().unwrap()
            }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(result["status"], "ok");

    // Now project_status works
    let status = ProjectStatus.call(json!({}), &ctx).await.unwrap();
    assert!(!status["project_root"].as_str().unwrap().is_empty());
    assert!(status["languages"].is_array());
    assert!(status["embeddings_model"].is_string());
}

#[tokio::test]
async fn activate_surfaces_project_hints_from_cargo_toml() {
    // Agents that never call `onboarding` should still see primary language,
    // manifest, entry points, and build commands in the activate response.
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/main.rs"), "fn main() {}").unwrap();

    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = ActivateProject
        .call(json!({ "path": dir.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    let hints = &result["project_hints"];
    assert_eq!(hints["primary_language"], "rust");
    assert_eq!(hints["manifest"], "Cargo.toml");
    assert_eq!(hints["entry_points"], json!(["src/main.rs"]));
    assert!(
        hints["build_commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "cargo test"),
        "hints must include cargo test: {hints:?}"
    );
    assert_eq!(hints["onboarded"], false);
}

#[tokio::test]
async fn activate_hints_empty_for_unrecognised_project() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    // No manifest file.

    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = ActivateProject
        .call(json!({ "path": dir.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    let hints = &result["project_hints"];
    assert!(hints["primary_language"].is_null());
    assert!(hints["manifest"].is_null());
    assert_eq!(hints["entry_points"], json!([]));
    assert_eq!(hints["build_commands"], json!([]));
}

#[tokio::test]
async fn activate_nonexistent_path_errors() {
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = ActivateProject
        .call(
            json!({
                "path": "/nonexistent/path/xyz"
            }),
            &ctx,
        )
        .await;
    assert!(result.is_err());
}

/// Shape B from `docs/issues/archive/2026-08-19-rendezvous-gate-latches-open-when-the-hook-goes-quiet.md`
/// — the mechanism that file called "a hypothesis wearing a conclusion's clothes",
/// isolated from `/clear`, from the companion plugin, and from any second session.
///
/// The asymmetry is six lines in `ActivateProject::call`: with the rendezvous gate
/// OPEN the ledger is preserved (only the project-scoped topic re-arms, and only on a
/// genuine switch); with it SHUT the whole ledger is cleared. `rendezvous_active` is
/// **monotone** — nothing closes it — so a companion hook that dies mid-process leaves
/// the gate latched open. A later `/clear` then mints a conversation that gets neither
/// path: no blunt re-arm here, and no rekey elsewhere, because the rekey was the dead
/// hook's job. That is the one case where Phase C is strictly less forgiving than the
/// blunt predecessor it replaced.
///
/// **Asserted on a tool-contract topic, deliberately.** `project-activation-bootstrap`
/// is the sole member of `PROJECT_SCOPED`, so the gate-OPEN path also drops it whenever
/// the activation registers as a switch — a test keyed on it would be measuring path
/// canonicalization, not the gate. `librarian` can only be removed by `clear()`, which
/// isolates the disputed branch and is the semantically right target: preserving
/// tool-contract guides the model already holds is exactly what the open gate is for.
///
/// This settles the MECHANISM only. It cannot measure how often a hook dies mid-process
/// — nothing in-process can, and the server keeps no state that would answer it.
#[tokio::test]
async fn rendezvous_gate_open_withholds_the_rearm_a_shut_gate_performs() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();

    // A dead hook looks exactly like this: gate latched open from an earlier stamp,
    // a topic already delivered, and no rekey — because rekeying was the hook's job.
    let mut led = crate::tools::guide_ledger::GuideLedger::default();
    led.insert("librarian".to_string());
    led.set_rendezvous_active(true);

    let ctx = ToolContext {
        agent: Agent::new(Some(dir.path().to_path_buf())).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(led)),
        workspace_override: None,
    };

    let activate = json!({ "path": dir.path().to_str().unwrap() });

    ActivateProject.call(activate.clone(), &ctx).await.unwrap();
    assert!(
        ctx.guide_hints_emitted.lock().contains("librarian"),
        "gate OPEN must leave a tool-contract topic suppressed — this is the starvation \
         path a dead hook produces, and the asymmetry the bug file describes"
    );

    // Same call, same project, gate SHUT: the blunt always-safe clear runs.
    ctx.guide_hints_emitted.lock().set_rendezvous_active(false);
    ActivateProject.call(activate, &ctx).await.unwrap();
    assert!(
        !ctx.guide_hints_emitted.lock().contains("librarian"),
        "gate SHUT must clear the ledger — without this half the assertion above would \
         pass even if activate had stopped touching the ledger entirely"
    );
}

/// Measured 2026-11-26, 48 h of `usage.db`: 14 of the 26 same-process `project_switch`
/// re-sends of the bootstrap guide went to the session's own home root. The model got that
/// guide when the session opened, so the way back home repeats text it already holds. A
/// foreign root still re-arms it. A compaction does not go through here: `post_compact`
/// clears the whole ledger.
#[tokio::test]
async fn returning_to_the_home_root_does_not_resend_the_bootstrap_guide() {
    use crate::prompts::SESSION_OPENING_GUIDE;
    let home = tempdir().unwrap();
    let foreign = tempdir().unwrap();
    std::fs::create_dir_all(home.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(foreign.path().join(".codescout")).unwrap();

    let mut led = crate::tools::guide_ledger::GuideLedger::default();
    led.insert(SESSION_OPENING_GUIDE.to_string());
    led.set_rendezvous_active(true);
    let ctx = ToolContext {
        agent: Agent::new(Some(home.path().to_path_buf())).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(led)),
        workspace_override: None,
    };

    // Away to a foreign root: the guide is re-armed. Without this half, the assertion
    // below would also pass if activate had stopped touching the ledger.
    ActivateProject
        .call(json!({ "path": foreign.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    assert!(
        !ctx.guide_hints_emitted
            .lock()
            .contains(SESSION_OPENING_GUIDE),
        "a switch to a foreign root must still re-arm the bootstrap guide"
    );

    // The model is sent the guide for the foreign root, then walks back home.
    ctx.guide_hints_emitted
        .lock()
        .insert(SESSION_OPENING_GUIDE.to_string());
    ActivateProject
        .call(json!({ "path": home.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    assert!(
        ctx.guide_hints_emitted
            .lock()
            .contains(SESSION_OPENING_GUIDE),
        "the way back to the home root must not re-arm a guide the session opened with"
    );
}

/// A genuine switch to a foreign root ships the short reminder, not the whole guide again:
/// the guide text is project-agnostic and the model holds it. The flag is what makes the
/// session opener choose the reminder; the way back to the home root sets nothing.
#[tokio::test]
async fn a_switch_to_a_foreign_root_flags_the_reminder_and_the_way_home_does_not() {
    use crate::prompts::SESSION_OPENING_GUIDE;
    let home = tempdir().unwrap();
    let foreign = tempdir().unwrap();
    std::fs::create_dir_all(home.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(foreign.path().join(".codescout")).unwrap();

    let mut led = crate::tools::guide_ledger::GuideLedger::default();
    led.insert(SESSION_OPENING_GUIDE.to_string());
    led.set_rendezvous_active(true);
    let ctx = ToolContext {
        agent: Agent::new(Some(home.path().to_path_buf())).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(led)),
        workspace_override: None,
    };

    ActivateProject
        .call(json!({ "path": foreign.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    assert!(
        ctx.guide_hints_emitted.lock().take_reminder_pending(),
        "a switch to a foreign root must flag the reminder"
    );

    ctx.guide_hints_emitted
        .lock()
        .insert(SESSION_OPENING_GUIDE.to_string());
    ActivateProject
        .call(json!({ "path": home.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    assert!(
        !ctx.guide_hints_emitted.lock().take_reminder_pending(),
        "the way back to the home root must not flag anything"
    );
}

/// A session whose ledger never held the opener has nothing to be reminded of: a foreign
/// activation as its first act must leave the whole guide to the opener.
#[tokio::test]
async fn a_switch_before_the_opener_was_ever_sent_flags_no_reminder() {
    let home = tempdir().unwrap();
    let foreign = tempdir().unwrap();
    std::fs::create_dir_all(home.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(foreign.path().join(".codescout")).unwrap();

    let mut led = crate::tools::guide_ledger::GuideLedger::default();
    led.set_rendezvous_active(true);
    let ctx = ToolContext {
        agent: Agent::new(Some(home.path().to_path_buf())).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(led)),
        workspace_override: None,
    };

    ActivateProject
        .call(json!({ "path": foreign.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    assert!(
        !ctx.guide_hints_emitted.lock().take_reminder_pending(),
        "a model that was never sent the opener must get the whole guide, not a reminder"
    );
}

#[tokio::test]
async fn activate_replaces_previous_project() {
    let dir1 = tempdir().unwrap();
    let dir2 = tempdir().unwrap();
    std::fs::create_dir_all(dir1.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir2.path().join(".codescout")).unwrap();

    let ctx = ToolContext {
        agent: Agent::new(Some(dir1.path().to_path_buf())).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // Activate dir2
    ActivateProject
        .call(
            json!({
                "path": dir2.path().to_str().unwrap()
            }),
            &ctx,
        )
        .await
        .unwrap();

    let status = ProjectStatus.call(json!({}), &ctx).await.unwrap();
    let root = status["project_root"].as_str().unwrap();
    assert!(root.contains(dir2.path().file_name().unwrap().to_str().unwrap()));
}

#[tokio::test]
async fn project_status_returns_all_sections() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let tool = ProjectStatus;
    let result = tool.call(json!({}), &ctx).await.unwrap();
    assert!(result["project_root"].is_string(), "missing project_root");
    assert!(result["languages"].is_array(), "missing languages field");
    assert!(
        result["embeddings_model"].is_string(),
        "missing embeddings_model field"
    );
    assert!(result.get("index").is_some(), "missing index section");
    assert!(
        result.get("libraries").is_some(),
        "missing libraries section"
    );
}
/// The bootstrap block and `index(action="status")` must read the SAME store.
/// `Agent::project_status` used to ask whether the legacy
/// `.codescout/embeddings/project.db` file existed, so a populated retrieval store
/// with no such file read "Not built" while `index(status)` said queryable.
/// docs/issues/archive/2026-11-04-semantic-bootstrap-disagrees-with-queryable-index.md
async fn bootstrap_has_index_with(name: &str, store_has_chunks: bool, legacy_marker: bool) -> bool {
    let dir = tempdir().unwrap();
    let config_dir = dir.path().join(".codescout");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::write(
        config_dir.join("project.toml"),
        format!("[project]\nname = \"{name}\"\n"),
    )
    .unwrap();
    if legacy_marker {
        let legacy = config_dir.join("embeddings");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("project.db"), b"").unwrap();
    }
    // The store's answer, in the cache `build_activation_response` also reads.
    super::index_status_put(name, store_has_chunks);
    let agent = Agent::new(None).await.unwrap();
    agent
        .activate(dir.path().to_path_buf(), None)
        .await
        .unwrap();
    agent.project_status().await.unwrap().has_index
}

#[tokio::test]
async fn bootstrap_reports_a_populated_store_as_built_without_the_legacy_file() {
    assert!(
        bootstrap_has_index_with("bootstrap-populated-no-marker", true, false).await,
        "a populated store with no legacy project.db must read as Built"
    );
}

#[tokio::test]
async fn bootstrap_reports_an_empty_store_as_not_built_despite_a_legacy_file() {
    assert!(
        !bootstrap_has_index_with("bootstrap-empty-with-marker", false, true).await,
        "an empty store must read as Not built even when a zero-byte legacy project.db exists"
    );
}

/// `workspace(action="status")` reads `.codescout/workspace.toml`, which is repository content
/// and can be a link to a FIFO. It used to `exists()` and then `read_to_string` it: no answer.
/// Runs the real call (and the `Agent::new` before it) on its own thread under a deadline, so a
/// regression is a failure and not a hung suite.
#[cfg(unix)]
#[test]
fn status_answers_when_workspace_toml_is_a_fifo_or_a_link_to_one() {
    /// `status` is slow on its own: ~19 s idle (measured here 2026-10-20 on the existing
    /// `project_status_returns_all_sections`, which has no workspace.toml at all) and ~60 s at 2x
    /// CPU oversubscription (the round-2 reviewer's figure). 120 s had about 2x headroom over the
    /// loaded figure, so a loaded gate could report a false "blocked reading a special file";
    /// 300 s is 5x. A blocked read never returns, so the deadline costs time only when red.
    const STATUS_DEADLINE: std::time::Duration = std::time::Duration::from_secs(300);

    /// One whole `Agent::new` + `status` on its own thread and runtime. `Agent::new` also reads
    /// `workspace.toml`, on the thread that polls it, so a blocked read there would stop any
    /// timer that shared the thread: the deadline has to be outside the runtime.
    fn status_with(mode: &'static str) -> Value {
        use crate::util::fs::special_file_fixtures::{make_fifo, within_deadline_of};
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let target = dir.path().join(".codescout").join("workspace.toml");
        match mode {
            "regular (control)" => {
                std::fs::write(&target, "[workspace]\nname = \"ctl\"\n").unwrap();
            }
            "fifo" => make_fifo(&target),
            _ => {
                let fifo = dir.path().join("elsewhere-pipe");
                make_fifo(&fifo);
                std::os::unix::fs::symlink(&fifo, &target).unwrap();
            }
        }
        let root = dir.path().to_path_buf();
        let what = format!("workspace(action=status) with workspace.toml = {mode}");
        let result = within_deadline_of(&what, STATUS_DEADLINE, move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let out = rt.block_on(async move {
                let agent = Agent::new(Some(root)).await.unwrap();
                let ctx = ToolContext {
                    agent,
                    lsp: lsp(),
                    output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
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
                ProjectStatus.call(json!({}), &ctx).await.unwrap()
            });
            // Dropping a runtime waits for its blocking tasks; the answer is what is under
            // test, not how fast background work winds down.
            rt.shutdown_background();
            out
        });
        drop(dir);
        result
    }

    let (control, fifo, linked) = std::thread::scope(|s| {
        let spawn = |mode| s.spawn(move || status_with(mode));
        let handles = [
            spawn("regular (control)"),
            spawn("fifo"),
            spawn("link to a fifo"),
        ];
        let mut out = Vec::new();
        for h in handles {
            match h.join() {
                Ok(v) => out.push(v),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        let mut it = out.into_iter();
        (it.next().unwrap(), it.next().unwrap(), it.next().unwrap())
    });
    assert_eq!(control["workspace"]["name"], "ctl", "{control:#}");
    for (mode, result) in [("fifo", fifo), ("link to a fifo", linked)] {
        assert!(result["project_root"].is_string(), "{mode}");
        assert!(
            result["workspace"].is_null(),
            "{mode}: an unreadable workspace.toml is no workspace section: {result:#}"
        );
    }
}

/// `status` must declare the binary that answered, through the real call.
///
/// The comparison this exists for is `status.server.git_sha` against the
/// sidecar's `written_by.git_sha` — "did the process answering me also write my
/// index state, and was either of them running code that no longer exists?" —
/// so the two must come from the same constructor. Asserting against
/// `current_writer()` rather than against a literal is what pins that: a copy
/// that drifted to its own snapshot would still look plausible in the JSON.
///
/// Unconditional by design. A field that appeared only when something was wrong
/// could not answer the question on a healthy day, and the failure it reports is
/// one where the operator's own belief about which build is serving them is the
/// thing in doubt.
#[tokio::test]
async fn project_status_declares_the_binary_that_answered() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = ProjectStatus.call(json!({}), &ctx).await.unwrap();

    let server = result
        .get("server")
        .unwrap_or_else(|| panic!("status must declare the serving binary: {result:#}"));
    let want = crate::retrieval::index_state::current_writer();

    assert_eq!(
        server["git_sha"], want.git_sha,
        "must be the SAME identity the sidecar writer stamps, so the two are \
         comparable: {result:#}"
    );
    assert_eq!(server["pid"], want.pid, "{result:#}");
    assert_eq!(
        server["git_dirty"], want.git_dirty,
        "a dirty build does not fully identify its code, and a reader comparing \
         shas needs to know that: {result:#}"
    );
    assert!(
        server.get("exe_deleted").is_some(),
        "the key must be present even where the answer is None — absence of the \
         KEY would read as 'not deleted' rather than 'could not tell': {result:#}"
    );
    assert_eq!(
        server["build_id"],
        json!(want.build_id),
        "the build id a reader compares against the sidecar's must come from the \
         same constructor: {result:#}"
    );
    // Without this the equality above passes with both sides `None` — which is the
    // state before the field was populated at all.
    #[cfg(target_os = "linux")]
    assert!(
        server["build_id"].is_string(),
        "on Linux the serving binary can hash its own bytes, so `null` here means \
         the identity was never computed: {result:#}"
    );
}

#[tokio::test]
async fn project_status_compact_shape() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = ProjectStatus.call(json!({}), &ctx).await.unwrap();

    // Flat config fields — no blob
    assert!(result["languages"].is_array(), "missing languages");
    assert!(
        result["embeddings_model"].is_string(),
        "missing embeddings_model"
    );
    assert!(
        result.get("config").is_none(),
        "config blob must be removed"
    );

    // Index section has status field, no drift
    assert!(
        result["index"]["status"].is_string(),
        "index.status must be present"
    );
    assert!(
        result["index"].get("drift").is_none(),
        "drift must not appear in project_status"
    );

    // Libraries section still present
    assert!(result["libraries"].is_object(), "libraries section missing");
}

// `#[serial_test::serial]` on this test and the four below it (two backend-
// classification tests that read ambient CODESCOUT_EMBEDDING_* env as ground
// truth, and two Task 8 tests that MUTATE it via `temp_env`): all five touch
// the same process-global env without going through a mutex that protects
// against an UNTAGGED reader. Bare `#[serial_test::serial]` (no group name,
// matching this file's own existing use at `index_status_cache_serves_stale_
// then_refreshes`) puts all five in the crate's one default serial group, so
// they can no longer interleave with EACH OTHER — which is the whole
// property needed, since no OTHER test in this file sets or unsets these
// specific names.
//
// Found the hard way, not designed in: the first version of the two Task 8
// tests below had no `#[serial]`, and one gate run failed
// `status_reports_the_live_backend_and_what_is_compiled_in` with
// `left: "remote-http" right: "local-onnx"` — its own ground-truth read landed
// inside the window where `project_status_embeddings_model_reflects_an_env_
// override_not_project_toml`'s `temp_env::async_with_vars` had the real
// CODESCOUT_EMBEDDING_MODEL set to an openai: value. `temp_env`'s own docs
// (and this crate's `tests/retrieval_unit.rs` comment on `set_var`) say a lock
// only protects its participants — an untagged reader was never one.
#[tokio::test]
#[serial_test::serial]
async fn status_reports_the_live_backend_and_what_is_compiled_in() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = ProjectStatus.call(json!({}), &ctx).await.unwrap();

    assert!(
        result["embeddings_model"].is_string(),
        "the existing flat field must survive"
    );

    // Ground truth, computed independently of `ProjectStatus::call` from the
    // same feature flags and the same env vars the implementation ultimately
    // reads (transitively, via `RetrievalConfig::from_env_and_project`), so a
    // hardcoded value in the implementation cannot coincidentally agree with
    // it. (Mutation check, verified by hand: hardcode `backend` in the
    // implementation to always "remote-http" -- this test then fails in a
    // clean shell with neither env var set, because the fresh tempdir below
    // has no project.toml, so the effective model is the built-in default
    // `local:AllMiniLML6V2Q` with no embedder_url, which never resolves to
    // "remote-http".)
    let mut expected_compiled_in: Vec<&str> = Vec::new();
    if cfg!(feature = "remote-embed") {
        expected_compiled_in.push("remote");
    }
    if cfg!(any(
        feature = "local-embed",
        feature = "local-embed-dynamic"
    )) {
        expected_compiled_in.push("local-onnx");
    }
    assert_eq!(
        result["embedding_compiled_in"],
        json!(expected_compiled_in),
        "must name exactly which backends this binary was compiled with"
    );

    // The embedding_env family (`CODESCOUT_EMBEDDING_URL`, or its deprecated
    // aliases `CODESCOUT_EMBEDDER_URL`/`CODESCOUT_EMBED_URL`) reaches the
    // effective embedder url through ONE resolver now (`embedding_env::read`,
    // Task 5b, `70ec79d5`) — reused here as a shared UTILITY, not as the
    // implementation under test: this test still derives `expected_backend`
    // itself rather than calling `backend_is_local`, which is the part that
    // would make it a tautology. The fresh tempdir has no project.toml, so no
    // file-based layer is in play.
    let embedder_url_set = crate::config::embedding_env::read(&crate::config::embedding_env::URL)
        .filter(|s| !s.trim().is_empty())
        .is_some();
    // Effective model, derived independently of `backend_is_local`/
    // `RetrievalConfig::from_env_and_project` but through the SAME shared
    // alias resolver those use (`embedding_env::read`), so this ladder tracks
    // whichever name a future rename adds rather than re-hardcoding today's
    // three. The fresh tempdir has no project.toml, so no file-based layer is
    // in play.
    let effective_model = crate::config::embedding_env::read(&crate::config::embedding_env::MODEL)
        .unwrap_or_else(|| "local:AllMiniLML6V2Q".to_string());
    let model_is_local =
        effective_model.starts_with("local:") || effective_model.starts_with("local-dir:");
    let expected_backend = if embedder_url_set {
        "remote-http"
    } else if model_is_local {
        if expected_compiled_in.contains(&"local-onnx") {
            "local-onnx"
        } else {
            "unavailable"
        }
    } else {
        "remote-http"
    };
    assert_eq!(
        result["embedding_backend"],
        json!(expected_backend),
        "must name the backend this config actually resolves to, not a fixed string"
    );
}

/// The divergence Task 8 exists to end: before this fix, `embeddings_model`
/// was `p.config.embeddings.model_or_default()` — a raw project.toml-only
/// read that never consulted env. Set project.toml to one model and
/// `CODESCOUT_EMBEDDING_MODEL` (the canonical env name) to a DIFFERENT one:
/// if `ProjectStatus` still read the old field, this would report the
/// project.toml value and fail. It must report the env value, with
/// `source: "env"`, matching exactly what `RetrievalConfig` — and therefore
/// the actual embedder — resolves to.
#[tokio::test]
#[serial_test::serial]
async fn project_status_embeddings_model_reflects_an_env_override_not_project_toml() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(
        dir.path().join(".codescout/project.toml"),
        "[project]\nname = \"t\"\n\n[embeddings]\nmodel = \"local:AllMiniLML6V2Q\"\n",
    )
    .unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = temp_env::async_with_vars(
        [(
            "CODESCOUT_EMBEDDING_MODEL",
            Some("openai:text-embedding-3-small"),
        )],
        async { ProjectStatus.call(json!({}), &ctx).await.unwrap() },
    )
    .await;

    assert_eq!(
        result["embeddings_model"],
        json!("openai:text-embedding-3-small"),
        "embeddings_model must be the RESOLVED value, not project.toml's own copy: {result}"
    );
    assert_eq!(
        result["embeddings"]["model"]["value"],
        json!("openai:text-embedding-3-small")
    );
    assert_eq!(result["embeddings"]["model"]["source"], json!("env"));
}

/// The other side of the same fix: no env override, so project.toml's OWN
/// model wins and the source says so — this is the "old field, still
/// correct in the no-env case" sanity check the env-override test above
/// cannot provide by itself (it only proves env-wins; this proves
/// config-still-works).
#[tokio::test]
#[serial_test::serial]
async fn project_status_embeddings_model_reports_config_when_no_env_overrides() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(
        dir.path().join(".codescout/project.toml"),
        "[project]\nname = \"t\"\n\n[embeddings]\nmodel = \"local:JinaEmbeddingsV2BaseCode\"\n",
    )
    .unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let unset: Vec<(&str, Option<&str>)> = crate::config::embedding_env::all_names()
        .into_iter()
        .map(|name| (name, None))
        .collect();
    let result = temp_env::async_with_vars(unset, async {
        ProjectStatus.call(json!({}), &ctx).await.unwrap()
    })
    .await;

    assert_eq!(
        result["embeddings_model"],
        json!("local:JinaEmbeddingsV2BaseCode")
    );
    assert_eq!(result["embeddings"]["model"]["source"], json!("config"));
}

/// I1 (final whole-branch review): the old rule computed `backend` purely
/// from "is local-onnx compiled in", never looking at the configured model
/// string. That misreports two real configurations: a lean build (no
/// `local-embed`) with an `ollama:`/`openai:` model and no url reported
/// `"unavailable"` even though the config works fine over the network,
/// and a `local-embed` build with the same model reported `"local-onnx"`
/// even though the live backend is `RemoteEmbedder` over Ollama, never
/// `LocalEmbedder`. `backend_is_local` (`client.rs:37-40`) is documented as
/// the single source of truth for exactly this question — this test varies
/// the *model string*, not just env, so it fails against the old
/// compiled-in-only rule regardless of which optional backends this
/// binary happens to have compiled in.
///
/// **Refined 2026-08-14.** I1's rationale was "the config works fine over the
/// network" — true whenever `remote-embed` is compiled, which it is by default.
/// A `--no-default-features` build turns that default feature off, and then no
/// arm of `create_embedder_with_config` can build an `ollama:` model at all; it
/// bails with "Unknown model". Reporting `remote-http` there claimed a working
/// network config for one that cannot build anything, so the expectation is now
/// feature-aware. I1's original assertion is preserved verbatim for every build
/// that has the feature — which is every default build, including CI's.
/// docs/issues/archive/2026-08-11-project-status-backend-misreports-bare-model-and-lean-build.md
#[tokio::test]
#[serial_test::serial]
async fn status_reports_remote_http_for_an_urlless_ollama_model_regardless_of_compiled_backends() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(
        dir.path().join(".codescout/project.toml"),
        "[project]\nname = \"test\"\n\n[embeddings]\nmodel = \"ollama:nomic-embed-text\"\n",
    )
    .unwrap();

    // Ambient env layers can override the model this test just set on disk (see the
    // sibling `status_reports_the_live_backend_and_what_is_compiled_in`) — if one is
    // present on this machine, the ground truth this test asserts no longer holds, so
    // skip rather than assert a premise that isn't true here. Read through
    // `embedding_env::read` so the canonical `CODESCOUT_EMBEDDING_*` names are covered
    // along with every deprecated alias.
    if crate::config::embedding_env::read(&crate::config::embedding_env::MODEL).is_some() {
        eprintln!(
            "skipping status_reports_remote_http_for_an_urlless_ollama_model_regardless_of_compiled_backends: \
                 an ambient CODESCOUT_EMBEDDING_MODEL (or deprecated alias) override is present"
        );
        return;
    }
    let embedder_url_set =
        crate::config::embedding_env::read(&crate::config::embedding_env::URL).is_some();
    if embedder_url_set {
        eprintln!(
            "skipping status_reports_remote_http_for_an_urlless_ollama_model_regardless_of_compiled_backends: \
                 an ambient embedder url is set, which always wins over the model"
        );
        return;
    }

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = ProjectStatus.call(json!({}), &ctx).await.unwrap();

    // Ground truth: an `ollama:` model with no url is never
    // `backend_is_local` (it doesn't start with `local:`/`local-dir:`), so
    // whether a *local* backend is compiled in cannot change the answer — that
    // is still what this test's name asserts. What does change it is whether
    // the *remote* backend it names is compiled at all.
    let expected = if cfg!(feature = "remote-embed") {
        "remote-http"
    } else {
        "unavailable"
    };
    assert_eq!(
        result["embedding_backend"],
        json!(expected),
        "an ollama: model with no url must report {expected} for this build \
         (remote-embed compiled: {}), got: {:?}",
        cfg!(feature = "remote-embed"),
        result["embedding_backend"]
    );
}

/// The sibling above covers the `ollama:` half of
/// `docs/issues/archive/2026-08-11-project-status-backend-misreports-bare-model-and-lean-build.md`.
/// This covers the other half: a **bare** model name with no url. Arm 6 of
/// `create_embedder_with_config` resolves such a name as a local ONNX model, so
/// with `local-embed` compiled in the live backend really is `LocalEmbedder` and
/// the status must say `local-onnx` — it used to say `remote-http`.
///
/// Gated on the feature because the classifier can only answer "local" when a
/// local backend exists to answer for; the `local-embed` CI lane runs this.
#[cfg(any(feature = "local-embed", feature = "local-embed-dynamic"))]
#[tokio::test]
#[serial_test::serial]
async fn status_reports_local_onnx_for_an_urlless_bare_model_name() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(
        dir.path().join(".codescout/project.toml"),
        "[project]\nname = \"test\"\n\n[embeddings]\nmodel = \"AllMiniLML6V2Q\"\n",
    )
    .unwrap();

    // Same ambient override layers the sibling test guards against: either one
    // replaces the model this test just wrote, invalidating its premise. Read through
    // `embedding_env::read` — the one resolver the production path uses, and the one the
    // sibling `status_reports_the_live_backend_and_what_is_compiled_in` uses — so the
    // canonical `CODESCOUT_EMBEDDING_*` names and every deprecated alias are covered. A
    // hand-typed pair of `std::env::var` calls omitted the canonical names entirely, so a
    // shell exporting only `CODESCOUT_EMBEDDING_URL` passed the guard and then resolved to
    // `remote-http`.
    if crate::config::embedding_env::read(&crate::config::embedding_env::MODEL).is_some() {
        eprintln!(
            "skipping status_reports_local_onnx_for_an_urlless_bare_model_name: \
             an ambient CODESCOUT_EMBEDDING_MODEL (or deprecated alias) override is present"
        );
        return;
    }
    if crate::config::embedding_env::read(&crate::config::embedding_env::URL).is_some() {
        eprintln!(
            "skipping status_reports_local_onnx_for_an_urlless_bare_model_name: \
             an ambient embedder url is set, which always wins over the model"
        );
        return;
    }

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = ProjectStatus.call(json!({}), &ctx).await.unwrap();

    assert_eq!(
        result["embedding_backend"],
        json!("local-onnx"),
        "a bare model name with no url resolves through arm 6 to a local ONNX \
         embedder, so the status must name it, got: {:?}",
        result["embedding_backend"]
    );
}

#[tokio::test]
async fn project_status_includes_memory_staleness() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // Create memories dir and a memory file
    let memories_dir = dir.path().join(".codescout/memories");
    std::fs::create_dir_all(&memories_dir).unwrap();
    std::fs::write(memories_dir.join("architecture.md"), "# Arch").unwrap();

    // Create anchored file and sidecar
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/server.rs"), "fn main() {}").unwrap();

    let anchors =
        crate::memory::anchors::seed_anchors(dir.path(), "Uses `src/server.rs`.").unwrap();
    crate::memory::anchors::write_anchor_file(
        &memories_dir.join("architecture.anchors.toml"),
        &anchors,
    )
    .unwrap();

    // Before change — should be fresh
    let result = ProjectStatus.call(json!({}), &ctx).await.unwrap();
    let staleness = &result["memory_staleness"];
    assert!(staleness["stale"].as_array().unwrap().is_empty());
    assert!(staleness["fresh"]
        .as_array()
        .unwrap()
        .contains(&json!("architecture")));

    // Modify the anchored file
    std::fs::write(dir.path().join("src/server.rs"), "fn changed() {}").unwrap();

    let result = ProjectStatus.call(json!({}), &ctx).await.unwrap();
    let staleness = &result["memory_staleness"];
    let stale = staleness["stale"].as_array().unwrap();
    assert_eq!(stale.len(), 1);
    assert_eq!(stale[0]["topic"], "architecture");
    assert!(stale[0]["changed_files"]
        .as_array()
        .unwrap()
        .contains(&json!("src/server.rs")));
}

/// Regression for the review of the leaf-link read fix: a linked anchor sidecar made
/// `check_all_memories` fail and the status tool dropped the whole `memory_staleness`
/// section, hiding every healthy stale topic.
#[cfg(unix)]
#[tokio::test]
async fn project_status_keeps_memory_staleness_when_one_sidecar_is_a_link() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let memories_dir = dir.path().join(".codescout/memories");
    std::fs::create_dir_all(&memories_dir).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/b.rs"), "v1").unwrap();
    std::fs::write(memories_dir.join("a.md"), "# a").unwrap();
    std::fs::write(memories_dir.join("b.md"), "# b").unwrap();
    std::fs::write(dir.path().join("secret.toml"), "x = 1\n").unwrap();
    std::os::unix::fs::symlink(
        dir.path().join("secret.toml"),
        memories_dir.join("a.anchors.toml"),
    )
    .unwrap();
    let anchors = crate::memory::anchors::seed_anchors(dir.path(), "Uses `src/b.rs`.").unwrap();
    crate::memory::anchors::write_anchor_file(&memories_dir.join("b.anchors.toml"), &anchors)
        .unwrap();
    std::fs::write(dir.path().join("src/b.rs"), "v2").unwrap();

    let result = ProjectStatus.call(json!({}), &ctx).await.unwrap();

    let staleness = &result["memory_staleness"];
    assert!(staleness.is_object(), "the section must survive: {result}");
    assert_eq!(staleness["stale"][0]["topic"], "b");
    assert_eq!(staleness["unreadable"][0]["topic"], "a");
}

#[tokio::test]
async fn activate_includes_cwd_hint() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    // Canonicalize to match Agent::activate's canonicalization
    // (resolves /var → /private/var on macOS, strips \\?\ prefix on Windows).
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let agent = Agent::new(None).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let input = json!({ "path": root.to_str().unwrap() });
    let result = ActivateProject.call(input, &ctx).await.unwrap();
    let hint = result["hint"].as_str().unwrap();
    assert!(
        hint.starts_with("CWD: "),
        "hint should start with CWD: but was: {hint}"
    );
    // Response paths are forward-slash normalized (RepoPath convention); the
    // raw canonicalized PathBuf renders with native separators on Windows.
    assert!(hint.contains(&crate::util::fs::to_forward_slash(&root)));
}

#[tokio::test]
async fn activate_hint_shows_switched_when_away_from_home() {
    let dir1 = tempdir().unwrap();
    let dir2 = tempdir().unwrap();
    std::fs::create_dir_all(dir1.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir2.path().join(".codescout")).unwrap();
    // Canonicalize to match Agent::new/activate's canonicalization
    // (resolves /var → /private/var on macOS, strips \\?\ prefix on Windows).
    let root1 = std::fs::canonicalize(dir1.path()).unwrap();
    let root2 = std::fs::canonicalize(dir2.path()).unwrap();
    let agent = Agent::new(Some(root1.clone())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let input = json!({ "path": root2.to_str().unwrap() });
    let result = ActivateProject.call(input, &ctx).await.unwrap();
    let hint = result["hint"].as_str().unwrap();
    // Non-home default is RO: "Browsing … (read-only). CWD: … — remember to workspace(action='activate', …)"
    assert!(
        hint.contains("remember to workspace"),
        "hint should warn to switch back: {hint}"
    );
    // Response paths are forward-slash normalized (RepoPath convention); the
    // raw canonicalized PathBufs render with native separators on Windows.
    assert!(
        hint.contains(&crate::util::fs::to_forward_slash(&root2)),
        "should contain new path: {hint}"
    );
    assert!(
        hint.contains(&crate::util::fs::to_forward_slash(&root1)),
        "should contain home path: {hint}"
    );
}

/// hamsa A-29 — the gate parses, and it parses CLOSED by default.
///
/// Pure, by convention: `docs/conventions/test-env-isolation.md` retired
/// `EnvGuard` + `#[serial]` crate-wide, so the env read stays at the edge and only
/// the decision is tested.
#[test]
fn pin_notice_gate_is_closed_unless_explicitly_opened() {
    for opener in ["1", "true"] {
        assert!(
            super::pin_notice_enabled_from(Some(opener)),
            "{opener:?} must open the gate"
        );
    }
    for closed in [
        None,
        Some(""),
        Some("0"),
        Some("false"),
        Some("yes"),
        Some("TRUE"),
    ] {
        assert!(
            !super::pin_notice_enabled_from(closed),
            "{closed:?} must leave the gate closed — anything but an explicit opener is off, \
             so an unvalidated intervention cannot reach production by typo"
        );
    }
}

/// hamsa A-29 — the notice CONTRASTS, and does not CONTRADICT.
///
/// A-26 measured that naming a tool in a routing line does not displace a strong
/// competing prior — what moved its number was explicitly contrasting the two and naming
/// the wrong one. The prior here is the restore instruction this text replaces.
///
/// The no-contradiction assertion is the one that earned its place. The first version
/// APPENDED to the existing hint, yielding adjacent sentences reading "remember to
/// workspace(action='activate', …) when done" and then "do not activate". That was found
/// by reading the real composed string out of a failing test, not from the source, and it
/// would have shipped into A-29's arms — measuring a muddled instruction instead of the
/// intended one. Both instructions are now CONDITIONED, so each says when it applies.
#[test]
fn pin_notice_contrasts_the_competing_prior_rather_than_naming_the_pin() {
    let text = super::workspace_pin_contrast(
        "Switched project (read-write). CWD: /home/me/work/other-repo",
        "/home/me/work/other-repo",
        "/home/me/work/home-repo",
    );

    assert!(
        text.contains("server-global"),
        "must state the SCOPE — an agent that does not know activation is process-wide \
         cannot infer it just clobbered a peer. Got: {text:?}"
    );
    assert!(
        text.contains("do not activate"),
        "must name the WRONG action, not just the right one (A-26). Got: {text:?}"
    );
    assert!(
        text.contains("workspace=\"/home/me/work/other-repo\""),
        "must give the pin already filled in with the path the agent just used, so the \
         remedy is copyable rather than derivable. Got: {text:?}"
    );

    // Both instructions must be CONDITIONED. Without their conditions the hint tells the
    // agent to activate and not to activate, in adjacent sentences.
    let dont = text.find("do not activate").expect("checked above");
    let restore = text
        .find("remember to workspace")
        .expect("restore clause must survive");
    assert!(
        restore > dont,
        "the restore clause must come AFTER the do-not-activate clause, so the reader \
         meets the general rule before its exception. Got: {text:?}"
    );
    for condition in [
        "If other agents are working concurrently",
        "If you are the only agent here",
    ] {
        assert!(
            text.contains(condition),
            "each instruction needs its condition or the two contradict — missing \
             {condition:?}. Got: {text:?}"
        );
    }
}

/// hamsa A-29 — DEFAULT OFF is the shipped behaviour, asserted on the REAL composed hint.
///
/// The first version of this test checked the gate parser and that the suffix string was
/// non-empty, and called that coverage. It was a green bar: forcing
/// `workspace_pin_notice_enabled()` to return `true` unconditionally left all 62 tests in
/// this module passing, so an unmeasured intervention could have shipped and nothing
/// would have failed. `activate_hint_shows_switched_when_away_from_home` cannot catch it
/// either — it asserts `contains`, which an appended suffix does not disturb.
///
/// So this drives a real activation and asserts on the hint the caller actually receives.
/// Same discipline as the inverted guards on A-25/A-26/A-27: an intervention that has not
/// been measured must not reach production by drift.
#[tokio::test]
async fn switch_away_hint_carries_no_pin_notice_while_the_gate_is_shut() {
    let dir1 = tempdir().unwrap();
    let dir2 = tempdir().unwrap();
    std::fs::create_dir_all(dir1.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir2.path().join(".codescout")).unwrap();
    let root1 = std::fs::canonicalize(dir1.path()).unwrap();
    let root2 = std::fs::canonicalize(dir2.path()).unwrap();
    let agent = Agent::new(Some(root1.clone())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let input = json!({ "path": root2.to_str().unwrap() });
    let result = ActivateProject.call(input, &ctx).await.unwrap();
    let hint = result["hint"].as_str().unwrap();

    // Sanity: this really is the switch-away branch, so the assertion below is not
    // vacuously true on some other hint.
    assert!(
        hint.contains("remember to workspace"),
        "expected the switch-away hint, got: {hint}"
    );

    for marker in ["server-global", "do not activate", "workspace=\""] {
        assert!(
            !hint.contains(marker),
            "the A-29 pin notice reached a shipped hint with the gate shut \
             (marker {marker:?}). It is UNMEASURED — A-29 has not run. Enable it only \
             via CODESCOUT_WORKSPACE_PIN_NOTICE. Hint was: {hint}"
        );
    }
}

#[tokio::test]
async fn activate_hint_shows_returned_when_back_home() {
    let dir1 = tempdir().unwrap();
    let dir2 = tempdir().unwrap();
    std::fs::create_dir_all(dir1.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir2.path().join(".codescout")).unwrap();
    // Canonicalize to match Agent::new/activate's canonicalization
    // (resolves /var → /private/var on macOS, strips \\?\ prefix on Windows).
    let root1 = std::fs::canonicalize(dir1.path()).unwrap();
    let root2 = std::fs::canonicalize(dir2.path()).unwrap();
    let agent = Agent::new(Some(root1.clone())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    // Switch away
    ActivateProject
        .call(json!({ "path": root2.to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    // Return home
    let result = ActivateProject
        .call(json!({ "path": root1.to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    let hint = result["hint"].as_str().unwrap();
    assert!(hint.contains("Returned to home project"), "hint: {hint}");
    // Response paths are forward-slash normalized (RepoPath convention); the
    // raw canonicalized PathBuf renders with native separators on Windows.
    assert!(hint.contains(&crate::util::fs::to_forward_slash(&root1)));
}

/// Activating the project that is already the active home project moved nothing. The hint
/// must not say "Returned to home project", which tells the caller that the server had been
/// pointed elsewhere. Albert's finding A-102.
#[tokio::test]
async fn activate_hint_says_already_home_when_the_root_did_not_change() {
    let dir1 = tempdir().unwrap();
    std::fs::create_dir_all(dir1.path().join(".codescout")).unwrap();
    let root1 = std::fs::canonicalize(dir1.path()).unwrap();
    let agent = Agent::new(Some(root1.clone())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = ActivateProject
        .call(json!({ "path": root1.to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    let hint = result["hint"].as_str().unwrap();
    assert!(
        !hint.contains("Returned to home project"),
        "the server was already on this project, hint: {hint}"
    );
    assert!(
        hint.contains("Already the active home project"),
        "hint: {hint}"
    );
    assert!(hint.contains(&crate::util::fs::to_forward_slash(&root1)));
}

/// Re-activating the home project with another `read_only` changes the access mode, so the hint
/// must not say "nothing changed". The same mode a second time still moves nothing.
#[tokio::test]
#[ignore = "read-only activation is off until the 2026-12-12 review: re-enable when AgentInner::resolve_read_only is restored"]
async fn activate_hint_names_a_mode_change_on_the_home_project() {
    let dir1 = tempdir().unwrap();
    std::fs::create_dir_all(dir1.path().join(".codescout")).unwrap();
    let root1 = std::fs::canonicalize(dir1.path()).unwrap();
    let agent = Agent::new(Some(root1.clone())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let path = root1.to_str().unwrap();
    let hint_of = |result: Value| result["hint"].as_str().unwrap().to_string();

    let to_ro = ActivateProject
        .call(json!({ "path": path, "read_only": true }), &ctx)
        .await
        .unwrap();
    let hint = hint_of(to_ro);
    assert!(!hint.contains("nothing changed"), "hint: {hint}");
    assert!(hint.contains("read-only"), "hint: {hint}");

    let to_rw = ActivateProject
        .call(json!({ "path": path, "read_only": false }), &ctx)
        .await
        .unwrap();
    let hint = hint_of(to_rw);
    assert!(!hint.contains("nothing changed"), "hint: {hint}");
    assert!(hint.contains("read-write"), "hint: {hint}");

    let same = ActivateProject
        .call(json!({ "path": path, "read_only": false }), &ctx)
        .await
        .unwrap();
    let hint = hint_of(same);
    assert!(hint.contains("nothing changed"), "hint: {hint}");
}

#[tokio::test]
async fn project_status_shows_workspace_projects() {
    let dir = tempdir().unwrap();
    let root = dir.path();

    // Create multi-project structure
    std::fs::write(root.join("build.gradle.kts"), "").unwrap();
    let mcp = root.join("mcp-server");
    std::fs::create_dir_all(&mcp).unwrap();
    std::fs::write(mcp.join("package.json"), r#"{"scripts":{"build":"tsc"}}"#).unwrap();

    // Create workspace.toml
    let codescout = root.join(".codescout");
    std::fs::create_dir_all(&codescout).unwrap();
    std::fs::write(
        codescout.join("workspace.toml"),
        r#"
[workspace]
name = "test"

[[project]]
id = "test"
root = "."
languages = ["kotlin"]

[[project]]
id = "mcp-server"
root = "mcp-server"
languages = ["typescript"]
depends_on = ["test"]
"#,
    )
    .unwrap();
    std::fs::write(
        codescout.join("project.toml"),
        "[project]\nname = \"test\"\nlanguages = [\"kotlin\"]\n",
    )
    .unwrap();

    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = ProjectStatus
        .call(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let ws = result.get("workspace");
    assert!(
        ws.is_some(),
        "project_status should include workspace section"
    );
    let projects = ws.unwrap().get("projects").unwrap().as_array().unwrap();
    assert_eq!(projects.len(), 2);
}

/// docs/issues/archive/2026-08-26-list-projects-reports-declared-projects-not-workspace-members.md
///
/// `status`/`list_projects` used to re-parse `.codescout/workspace.toml` and report
/// only its declared `[[project]]` array. A sub-project codescout auto-discovers by
/// manifest walk needs no declaration at all — `activate`'s workspace table and
/// `memory(project_id=...)` both already know about it — so the one surface
/// documented as "how to list valid project ids" could omit a valid id. This
/// declares 2 projects (root + `declared-svc`) but a manifest makes a 3rd,
/// `extra-service`, live and undeclared.
#[tokio::test]
async fn project_status_reports_a_live_discovered_project_the_declared_config_omits() {
    let dir = tempdir().unwrap();
    let root = dir.path();

    std::fs::write(root.join("build.gradle.kts"), "").unwrap();

    let declared_svc = root.join("declared-svc");
    std::fs::create_dir_all(&declared_svc).unwrap();
    std::fs::write(
        declared_svc.join("package.json"),
        r#"{"scripts":{"build":"tsc"}}"#,
    )
    .unwrap();

    let extra_service = root.join("extra-service");
    std::fs::create_dir_all(&extra_service).unwrap();
    std::fs::write(
        extra_service.join("package.json"),
        r#"{"scripts":{"build":"tsc"}}"#,
    )
    .unwrap();

    let codescout = root.join(".codescout");
    std::fs::create_dir_all(&codescout).unwrap();
    // Deliberately omits "extra-service" — exactly like the bug's own
    // reproduction on this repo (codescout-embed was live but undeclared).
    std::fs::write(
        codescout.join("workspace.toml"),
        r#"
[workspace]
name = "test"

[[project]]
id = "test"
root = "."
languages = ["kotlin"]

[[project]]
id = "declared-svc"
root = "declared-svc"
languages = ["typescript"]
depends_on = ["test"]
"#,
    )
    .unwrap();
    std::fs::write(
        codescout.join("project.toml"),
        "[project]\nname = \"test\"\nlanguages = [\"kotlin\"]\n",
    )
    .unwrap();

    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = ProjectStatus
        .call(serde_json::json!({}), &ctx)
        .await
        .unwrap();
    let projects = result["workspace"]["projects"].as_array().unwrap();
    assert_eq!(
        projects.len(),
        3,
        "declared config names 2 projects, but a manifest makes 3 live — status \
         must report the live count, matching what activate() already shows and \
         what memory(project_id=...) already accepts: {projects:?}"
    );
    assert!(
        projects.iter().any(|p| p["id"] == "extra-service"),
        "the undeclared-but-discovered sub-project must appear by its live id: {projects:?}"
    );
    let declared = projects
        .iter()
        .find(|p| p["id"] == "declared-svc")
        .expect("the declared sub-project must still appear: {projects:?}");
    assert_eq!(
        declared["depends_on"],
        serde_json::json!(["test"]),
        "depends_on is metadata discovery cannot supply and must still be looked \
         up from the declared config by id, same as Agent::workspace_summary: {declared:?}"
    );
}

/// The load-bearing half of the worktree-divergence fix: the formatter tests
/// below would pass even if the block were never emitted. This one activates a
/// real linked-worktree root and asserts the response actually carries it.
///
/// docs/issues/archive/2026-08-15-worktree-memory-set-and-subproject-topology-diverge.md
#[tokio::test]
async fn activating_a_linked_worktree_reports_the_divergence_it_creates() {
    let dir = tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();

    // A linked worktree is identified by `.git` being a FILE whose `gitdir:`
    // pointer contains a `worktrees` component — not by asking git.
    let wt = base.join("main/.worktrees/feat");
    std::fs::create_dir_all(wt.join(".codescout")).unwrap();
    std::fs::write(wt.join("Cargo.toml"), "[package]\nname=\"x\"\n").unwrap();
    // Build the gitdir pointer from the pre-canonicalization dir path: on Windows,
    // std::fs::canonicalize() yields a `\\?\`-verbatim path, and verbatim paths only
    // treat `\` as a separator — a `/`-joined suffix there would never be found by
    // is_linked_worktree's Path::components() walk. Real `git worktree add` never
    // writes verbatim pointers, so the non-canonical form here matches production.
    std::fs::write(
        wt.join(".git"),
        format!(
            "gitdir: {}/main/.git/worktrees/feat\n",
            dir.path().display()
        ),
    )
    .unwrap();

    let agent = Agent::new(Some(wt.clone())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = ActivateProject
        .call(serde_json::json!({"path": wt.to_string_lossy()}), &ctx)
        .await
        .unwrap();

    let wt_block = result
        .get("worktree")
        .unwrap_or_else(|| panic!("no worktree block on a linked-worktree activation: {result}"));
    assert!(
        wt_block["main_root"]
            .as_str()
            .is_some_and(|m| m.ends_with("main")),
        "the notice must name the main checkout so the caller can compare, got: {wt_block}"
    );
    assert_eq!(
        wt_block["topology"], "inferred",
        "no .codescout/workspace.toml here — it is gitignored and does not travel \
         into a worktree — so the sub-project list is auto-detected, got: {wt_block}"
    );
    assert!(
        wt_block["memories_are_this_checkouts"].is_string(),
        "the memory set is this commit's, and that has to be said: {wt_block}"
    );
}

/// The third topology state, and the one that stops the hint from lying. Since
/// `load_discover_settings` reads through to the main checkout, a worktree whose
/// main HAS a `workspace.toml` no longer diverges — reporting it as "inferred"
/// with "ran with defaults" would assert something measurably false about the walk
/// that just ran.
///
/// The discriminator against the sibling test above is one file: `main/.codescout/
/// workspace.toml`. Nothing else differs.
///
/// docs/issues/archive/2026-08-15-worktree-memory-set-and-subproject-topology-diverge.md
#[tokio::test]
async fn a_worktree_whose_main_has_workspace_toml_reports_inherited_topology() {
    let dir = tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();

    // The one thing the sibling test does not do.
    std::fs::create_dir_all(base.join("main/.codescout")).unwrap();
    std::fs::write(
        base.join("main/.codescout/workspace.toml"),
        "exclude_projects = [\"fixtures\"]\n[workspace]\nname = \"t\"\ndiscovery_max_depth = 3\n",
    )
    .unwrap();

    let wt = base.join("main/.worktrees/feat");
    std::fs::create_dir_all(wt.join(".codescout")).unwrap();
    std::fs::write(wt.join("Cargo.toml"), "[package]\nname=\"x\"\n").unwrap();
    // Build the gitdir pointer from the pre-canonicalization dir path: on Windows,
    // std::fs::canonicalize() yields a `\\?\`-verbatim path, and verbatim paths only
    // treat `\` as a separator — a `/`-joined suffix there would never be found by
    // is_linked_worktree's Path::components() walk. Real `git worktree add` never
    // writes verbatim pointers, so the non-canonical form here matches production.
    std::fs::write(
        wt.join(".git"),
        format!(
            "gitdir: {}/main/.git/worktrees/feat\n",
            dir.path().display()
        ),
    )
    .unwrap();

    let agent = Agent::new(Some(wt.clone())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = ActivateProject
        .call(serde_json::json!({"path": wt.to_string_lossy()}), &ctx)
        .await
        .unwrap();

    let wt_block = result
        .get("worktree")
        .unwrap_or_else(|| panic!("no worktree block on a linked-worktree activation: {result}"));
    assert_eq!(
        wt_block["topology"], "inherited",
        "the main checkout has a workspace.toml, so discovery read it rather than \
         running with defaults, got: {wt_block}"
    );
    let hint = wt_block["topology_hint"].as_str().unwrap_or_default();
    assert!(
        hint.contains("MAIN"),
        "the hint must say where the settings came from, got: {hint}"
    );
    assert!(
        !hint.contains("ran with defaults"),
        "reporting defaults here would be the exact falsehood this state exists to \
         prevent, got: {hint}"
    );
}

/// The other side: a plain checkout must not grow a worktree block, or the
/// notice becomes noise in every ordinary session.
#[tokio::test]
async fn activating_a_plain_checkout_adds_no_worktree_block() {
    let dir = tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[package]\nname=\"x\"\n").unwrap();

    let agent = Agent::new(Some(root.clone())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = ActivateProject
        .call(serde_json::json!({"path": root.to_string_lossy()}), &ctx)
        .await
        .unwrap();
    assert!(
        result.get("worktree").is_none(),
        "a plain checkout has no divergence to report, got: {result}"
    );
}

#[tokio::test]
async fn activate_project_switches_focus_by_id() {
    let dir = tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();

    // Create multi-project structure
    std::fs::write(root.join("build.gradle.kts"), "").unwrap();
    let mcp = root.join("mcp-server");
    std::fs::create_dir_all(&mcp).unwrap();
    std::fs::write(mcp.join("package.json"), r#"{"scripts":{"build":"tsc"}}"#).unwrap();

    let agent = Agent::new(Some(root.clone())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // Initially focused on root project
    let root_path = ctx.agent.require_project_root().await.unwrap();
    assert_eq!(root_path, root);

    // Switch focus to mcp-server by ID
    let result = ActivateProject
        .call(serde_json::json!({"path": "mcp-server"}), &ctx)
        .await
        .unwrap();
    assert_eq!(result["status"], "ok");

    // Now focused on mcp-server
    let new_root = ctx.agent.require_project_root().await.unwrap();
    assert_eq!(new_root, root.join("mcp-server"));
}

#[tokio::test]
async fn activate_project_unknown_id_with_no_slash_returns_error() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("Cargo.toml"), "[package]\nname=\"test\"\n").unwrap();

    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // "unknown-project" has no slash and does not exist as a project ID or a path
    let result = ActivateProject
        .call(serde_json::json!({"path": "unknown-project"}), &ctx)
        .await;
    // Should fail: not a known project ID, and not a valid directory path
    assert!(
        result.is_err() || result.as_ref().unwrap().get("error").is_some(),
        "expected error or error field, got: {:?}",
        result
    );
}

/// `post_compact=true` clears the ledger EVEN when the rendezvous is live, and this test
/// exists because the opposite is the attractive answer.
///
/// Bug `f6a748bcbeee1652` observes that the adjacent branch in `ActivateProject::call`
/// skips its own blunt clear when `rendezvous_active()`, so converging the two looks like
/// removing an asymmetry. It is not. That branch's event is a `/clear`, which the poll CAN
/// see: `Rendezvous::poll` returns the new session id when it CHANGES. A compaction changes
/// nothing it can see — the session id is identical across one ("a repeated stamp of the
/// SAME session must be silent"). A live companion is therefore not evidence about whether
/// a compaction happened. What IS evidence is the `SessionStart` source the companion has
/// stamped since `claude-plugins:cf5ea29c`, and `ba3a787e` gates on that record instead —
/// see `post_compact_keeps_the_ledger_when_the_last_session_start_was_not_a_compaction`.
/// This test pins the other side: live rendezvous, NO recorded source, still clears.
///
/// Gating here would mean a genuine compaction never re-arms the ledger for any session
/// running the companion — which is every session in this repo — trading an n=1 over-serve
/// for an under-serve on every real compaction. The gating was implemented, caught in
/// review, and reverted; this assertion is what makes re-proposing it red.
#[tokio::test]
async fn post_compact_clears_even_when_the_rendezvous_is_active() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();

    let mut led = crate::tools::guide_ledger::GuideLedger::default();
    led.insert("librarian".to_string());
    led.set_rendezvous_active(true);

    let ctx = ToolContext {
        agent: Agent::new(Some(dir.path().to_path_buf())).await.unwrap(),
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(led)),
        workspace_override: None,
    };

    let result = ProjectStatus
        .call(json!({"post_compact": true}), &ctx)
        .await
        .unwrap();
    assert_eq!(result["flushed"], json!(true), "expected flushed:true");
    assert!(
        !ctx.guide_hints_emitted.lock().contains("librarian"),
        "post_compact must clear the ledger even with a live rendezvous. The poll reports a \
         CHANGED session id, which a compaction never produces, so liveness is not evidence \
         about compaction. Gating on it under-serves guides on every real compaction for any \
         session running the companion."
    );
}

/// The other half of the sandwich above: with no rendezvous to trust (hookless client,
/// or the companion has never reported in), the historical blunt clear must still run —
/// this is `docs/issues/archive/2026-08-31-post-compact-clears-the-ledger-with-no-compaction-check.md`'s
/// own "degrade to today's behaviour on absence" design, and the case the ledger being
/// gated must not silently break.
#[tokio::test]
async fn post_compact_still_clears_when_rendezvous_is_unverifiable() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();

    let mut led = crate::tools::guide_ledger::GuideLedger::default();
    led.insert("librarian".to_string());
    led.set_rendezvous_active(false);

    let ctx = ToolContext {
        agent: Agent::new(Some(dir.path().to_path_buf())).await.unwrap(),
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(led)),
        workspace_override: None,
    };

    let result = ProjectStatus
        .call(json!({"post_compact": true}), &ctx)
        .await
        .unwrap();
    assert_eq!(result["flushed"], json!(true), "expected flushed:true");
    assert!(
        !ctx.guide_hints_emitted.lock().contains("librarian"),
        "with no verifiable rendezvous, the blunt always-safe clear must still run — this \
         is the fallback the bug file's design keeps deliberately, and without this half \
         the assertion above would pass even if the gate were inverted"
    );
}

async fn post_compact_ctx(
    led: crate::tools::guide_ledger::GuideLedger,
    dir: &std::path::Path,
) -> ToolContext {
    ToolContext {
        agent: Agent::new(Some(dir.to_path_buf())).await.unwrap(),
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(led)),
        workspace_override: None,
    }
}

/// Regression for `docs/issues/archive/2026-08-31-post-compact-clears-the-ledger-with-no-compaction-check.md`:
/// a `post_compact=true` call made after a plain `/mcp` reconnect — no compaction — wiped
/// the whole ledger (~49 KB re-delivered, measured). When the companion has recorded that
/// the conversation's last `SessionStart` was NOT a compaction, the clear is skipped; the
/// LSP flush still runs, since it is cheap and idempotent. Unlike the reverted gate the
/// test above pins, this keys on the event itself (`hook_source`), not on liveness.
#[tokio::test]
async fn post_compact_keeps_the_ledger_when_the_last_session_start_was_not_a_compaction() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let mut led = crate::tools::guide_ledger::GuideLedger::default();
    led.insert("librarian".to_string());
    led.set_rendezvous_active(true);
    led.set_session_start_source(Some("resume".to_string()));
    let ctx = post_compact_ctx(led, dir.path()).await;

    let result = ProjectStatus
        .call(json!({"post_compact": true}), &ctx)
        .await
        .unwrap();
    assert_eq!(result["flushed"], json!(true), "the LSP flush still runs");
    assert!(
        ctx.guide_hints_emitted.lock().contains("librarian"),
        "no compaction since the last session start ⇒ nothing was summarized out of context, \
         so the ledger must survive a mistaken post_compact call"
    );
    assert_eq!(
        result["ledger"],
        json!("kept"),
        "the response must say the clear was skipped"
    );
}

/// The sandwich's other half for the new gate: a genuine compaction still clears. Without
/// it, a gate that never clears would pass the test above.
#[tokio::test]
async fn post_compact_clears_when_the_last_session_start_was_a_compaction() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let mut led = crate::tools::guide_ledger::GuideLedger::default();
    led.insert("librarian".to_string());
    led.set_rendezvous_active(true);
    led.set_session_start_source(Some("compact".to_string()));
    let ctx = post_compact_ctx(led, dir.path()).await;

    let result = ProjectStatus
        .call(json!({"post_compact": true}), &ctx)
        .await
        .unwrap();
    assert_eq!(result["ledger"], json!("cleared"));
    assert!(
        !ctx.guide_hints_emitted.lock().contains("librarian"),
        "a real compaction summarized the guides out of context, so they must re-arm"
    );
}

/// A compaction summarizes the printed readmes and the core card of the box CLI out of context, and
/// the CLI keeps them in `box-<session id>`, a ledger the handler does not hold. The handler loads
/// that file and re-arms the topics; other topics of the file stay.
#[tokio::test]
async fn post_compact_re_arms_the_box_readme_and_card_topics_in_the_box_ledger() {
    use crate::tools::guide_ledger::GuideLedger;
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let hints = tempdir().unwrap();
    let mut box_ledger = GuideLedger::load("box-sess-x", Some(hints.path().to_path_buf()));
    box_ledger.insert("box-core".to_string());
    box_ledger.insert("box-readme#aaaa1111/k/bbbb2222".to_string());
    box_ledger.insert("another-topic".to_string());
    let mut led = GuideLedger::load("sess-x", Some(hints.path().to_path_buf()));
    led.insert("librarian".to_string());
    led.set_rendezvous_active(true);
    led.set_session_start_source(Some("compact".to_string()));
    let ctx = post_compact_ctx(led, dir.path()).await;

    let result = ProjectStatus
        .call(json!({"post_compact": true}), &ctx)
        .await
        .unwrap();
    assert_eq!(result["ledger"], json!("cleared"));
    let after = GuideLedger::load("box-sess-x", Some(hints.path().to_path_buf()));
    assert!(!after.contains("box-core"), "the card topic is re-armed");
    assert!(
        !after.contains("box-readme#aaaa1111/k/bbbb2222"),
        "a readme topic is re-armed"
    );
    assert!(after.contains("another-topic"), "other topics stay");
}

/// The other half: after a plain reconnect nothing was summarized out of context, so the box
/// ledger stays as the handler's own ledger does.
#[tokio::test]
async fn post_compact_after_a_plain_reconnect_leaves_the_box_ledger_alone() {
    use crate::tools::guide_ledger::GuideLedger;
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let hints = tempdir().unwrap();
    let mut box_ledger = GuideLedger::load("box-sess-y", Some(hints.path().to_path_buf()));
    box_ledger.insert("box-core".to_string());
    box_ledger.insert("box-readme#aaaa1111/k/bbbb2222".to_string());
    let mut led = GuideLedger::load("sess-y", Some(hints.path().to_path_buf()));
    led.set_rendezvous_active(true);
    led.set_session_start_source(Some("resume".to_string()));
    let ctx = post_compact_ctx(led, dir.path()).await;

    let result = ProjectStatus
        .call(json!({"post_compact": true}), &ctx)
        .await
        .unwrap();
    assert_eq!(result["ledger"], json!("kept"));
    let after = GuideLedger::load("box-sess-y", Some(hints.path().to_path_buf()));
    assert!(after.contains("box-core"));
    assert!(after.contains("box-readme#aaaa1111/k/bbbb2222"));
}

/// After a `/clear` the server's ledger has the conversation's new id, and `codescout box` still
/// runs under the id the server was spawned with. A compaction must reach that ledger too.
#[tokio::test]
async fn post_compact_re_arms_the_box_ledger_of_the_cli_session_after_a_clear() {
    use crate::tools::guide_ledger::GuideLedger;
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let hints = tempdir().unwrap();
    let mut box_ledger = GuideLedger::load("box-spawn-x", Some(hints.path().to_path_buf()));
    box_ledger.insert("box-core".to_string());
    box_ledger.insert("box-readme#aaaa1111/k/bbbb2222".to_string());
    let mut led = GuideLedger::load("conv-new", Some(hints.path().to_path_buf()));
    led.set_cli_session(Some("spawn-x".to_string()));
    led.set_rendezvous_active(true);
    led.set_session_start_source(Some("compact".to_string()));
    let ctx = post_compact_ctx(led, dir.path()).await;

    let result = ProjectStatus
        .call(json!({"post_compact": true}), &ctx)
        .await
        .unwrap();
    assert_eq!(result["ledger"], json!("cleared"));
    let after = GuideLedger::load("box-spawn-x", Some(hints.path().to_path_buf()));
    assert!(!after.contains("box-core"));
    assert!(!after.contains("box-readme#aaaa1111/k/bbbb2222"));
}

#[tokio::test]
async fn post_compact_flushes_lsp_clients_and_returns_flushed() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // post_compact=true should return flushed:true without the normal status fields
    let result = ProjectStatus
        .call(json!({"post_compact": true}), &ctx)
        .await
        .unwrap();
    assert_eq!(result["flushed"], json!(true), "expected flushed:true");
    assert!(result["hint"].is_string(), "expected hint string");
    // Normal status fields must NOT be present in the compact-flush response
    assert!(
        result.get("project_root").is_none(),
        "post_compact response must not include project_root"
    );

    // post_compact=false (or absent) should return the normal status response
    let result = ProjectStatus
        .call(json!({"post_compact": false}), &ctx)
        .await
        .unwrap();
    assert!(
        result["project_root"].is_string(),
        "normal call must include project_root"
    );
}

/// The `post_compact` hint must price the flush, not merely describe its mechanism.
///
/// `docs/issues/archive/2026-08-28-post-compact-flush-leaves-first-nav-call-to-pay-cold-start.md`
/// (`open-issue-work-queue:BL-49`). The restart is lazy, so the next navigation call
/// pays the language-server start — on a 1697-file Rust crate that once exceeded the
/// 60s tool timeout and returned nothing. The old hint read "Clients restart
/// automatically on the next navigation call (symbol_at, references)": true about the
/// mechanism, silent about who pays.
///
/// Measured 2026-08-30, and it is why this test does not simply demand the word
/// "cold": the cost is real but NOT unconditional. `rust-analyzer` runs under a
/// workspace-keyed `codescout mux` process (`--idle-timeout 180`), not under the
/// codescout server that uses it, so `shutdown_all` drains this server's client map
/// while the language server survives. A flush followed 18 minutes later by
/// `references` returned immediately and spawned no new process — served by a mux a
/// *different session's* server had started. A hint promising an unconditional cold
/// start would be as wrong as one promising none.
///
/// Both assertions fail on a revert to the old text, which names neither the remedy
/// nor the shared-server caveat. Lowercased because a sibling assertion in
/// `src/retrieval/sync.rs` was written case-brittle and had to be repaired.
#[tokio::test]
async fn post_compact_hint_prices_the_flush_rather_than_only_describing_the_mechanism() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = ProjectStatus
        .call(json!({"post_compact": true}), &ctx)
        .await
        .unwrap();
    let hint = result["hint"]
        .as_str()
        .expect("post_compact response must carry a hint")
        .to_lowercase();

    assert!(
        hint.contains("re-run"),
        "the hint must name the remedy for a first navigation call that stalls, \
         since the caller otherwise cannot tell a slow start from a dead tool: {hint}"
    );
    assert!(
        hint.contains("another session"),
        "the hint must say the language server is shared across sessions in this \
         workspace, so the cost is conditional rather than certain: {hint}"
    );
}

/// docs/issues/archive/2026-08-15-worktree-memory-set-and-subproject-topology-diverge.md
///
/// A worktree activation serves that commit's memories and, because
/// `workspace.toml` is gitignored and therefore absent, an unpruned sub-project
/// walk. Both used to be silent. The compact line is what most callers read, so
/// the divergence has to reach it — not just the JSON.
#[test]
fn a_worktree_activation_says_the_memory_count_is_this_checkouts() {
    let result = json!({
        "status": "ok",
        "project": "codescout",
        "project_root": "/repo/.worktrees/feat",
        "read_only": false,
        "memories": ["arch", "conventions"],
        "index": {"status": "indexed"},
        "worktree": {
            "main_root": "/repo",
            "topology": "configured",
            "memories_are_this_checkouts": "2 memory topics come from THIS worktree's commit.",
        },
        "hint": "CWD: ..."
    });
    let compact = format_activate_project(&result);
    assert!(
        compact.contains("linked worktree"),
        "a worktree activation must announce itself, got: {compact}"
    );
    assert!(
        !compact.contains("topology inferred"),
        "workspace.toml was present here, so the topology is declared: {compact}"
    );
}

/// The sharper half: no `workspace.toml` means the sub-project walk ran with no
/// `exclude_projects`, so the list is auto-detected and likely wider than main's.
/// An agent that reads it as declared topology draws a wrong conclusion.
#[test]
fn a_worktree_without_workspace_toml_marks_its_topology_inferred() {
    let result = json!({
        "status": "ok",
        "project": "codescout",
        "project_root": "/repo/.worktrees/feat",
        "read_only": false,
        "memories": [],
        "index": {"status": "indexed"},
        "worktree": {
            "main_root": "/repo",
            "topology": "inferred",
            "topology_hint": "No .codescout/workspace.toml here ...",
        },
        "hint": "CWD: ..."
    });
    let compact = format_activate_project(&result);
    assert!(
        compact.contains("topology inferred"),
        "an inferred topology must say so, got: {compact}"
    );
}

/// The compact line is what most callers actually read, so the third state has to
/// reach it too. "inherited" must not fall through to the bare `_` arm — that would
/// render identically to a worktree with its own declared workspace.toml, losing the
/// one fact this state exists to convey.
#[test]
fn a_worktree_inheriting_its_topology_says_so_on_the_compact_line() {
    let result = json!({
        "status": "ok",
        "project": "codescout",
        "project_root": "/repo/.worktrees/feat",
        "read_only": false,
        "languages": ["rust"],
        "index": {"status": "indexed"},
        "worktree": {
            "main_root": "/repo",
            "topology": "inherited",
            "topology_hint": "No .codescout/workspace.toml here ... read the MAIN checkout's ...",
            "memories_are_this_checkouts": "2 memory topics come from THIS worktree's commit.",
        },
    });

    let compact = format_activate_project(&result);

    assert!(
        compact.contains("topology inherited from main"),
        "an inherited topology must say so, got: {compact}"
    );
    assert!(
        !compact.contains("topology inferred"),
        "inherited is not inferred — discovery used real settings, got: {compact}"
    );
}

/// The common case pays nothing: a plain checkout gets no worktree block and no
/// extra words on the summary line.
#[test]
fn a_plain_checkout_activation_says_nothing_about_worktrees() {
    let result = json!({
        "status": "ok",
        "project": "codescout",
        "project_root": "/repo",
        "read_only": false,
        "memories": [],
        "index": {"status": "indexed"},
        "hint": "CWD: /repo"
    });
    let compact = format_activate_project(&result);
    assert!(
        !compact.contains("worktree"),
        "no worktree, nothing to say, got: {compact}"
    );
}

#[test]
fn format_activate_project_rw_compact() {
    let result = json!({
        "status": "ok",
        "project": "my-project",
        "project_root": "/home/user/my-project",
        "read_only": false,
        "memories": ["arch", "conventions", "gotchas"],
        "index": {"status": "not_indexed"},
        "hint": "CWD: /home/user/my-project"
    });
    let compact = format_activate_project(&result);
    assert_eq!(
        compact,
        "activated · my-project (rw) · 3 memories · index: not_indexed"
    );
}

#[test]
fn format_activate_project_prepends_legacy_index_banner() {
    let result = json!({
        "status": "ok",
        "project": "my-project",
        "project_root": "/home/user/my-project",
        "read_only": false,
        "memories": [],
        "index": {"status": "indexed"},
        "legacy_semantic_index": {
            "path": "/home/user/my-project/.codescout/embeddings/project.db",
            "hint": "Run `codescout migrate-memories` to port memories to Qdrant, then delete this file.",
        },
        "hint": "CWD: /home/user/my-project"
    });
    let compact = format_activate_project(&result);
    assert!(
        compact.starts_with("⚠ LEGACY INDEX: run `codescout migrate-memories`"),
        "expected legacy-index banner prepended, got:\n{compact}"
    );
    assert!(compact.contains("activated · my-project (rw)"));
}

#[test]
fn format_activate_project_no_legacy_banner_when_absent() {
    let result = json!({
        "status": "ok",
        "project": "my-project",
        "project_root": "/home/user/my-project",
        "read_only": false,
        "memories": [],
        "index": {"status": "indexed"},
        "hint": "CWD: /home/user/my-project"
    });
    let compact = format_activate_project(&result);
    assert!(!compact.contains("LEGACY INDEX"));
}

#[test]
fn format_activate_project_stacks_legacy_under_stale_warning() {
    let result = json!({
        "status": "ok",
        "project": "my-project",
        "project_root": "/home/user/my-project",
        "read_only": false,
        "memories": [],
        "index": {"status": "indexed"},
        "legacy_semantic_index": { "path": "/x/y", "hint": "..." },
        "system_prompt_stale": {
            "stored_version": 1,
            "current_version": 5,
        },
        "hint": "CWD: /home/user/my-project"
    });
    let compact = format_activate_project(&result);
    let lines: Vec<&str> = compact.lines().collect();
    assert_eq!(lines.len(), 3, "expected 3 lines, got:\n{compact}");
    assert!(lines[0].contains("SYSTEM PROMPT STALE"));
    assert!(lines[1].contains("LEGACY INDEX"));
    assert!(lines[2].starts_with("activated · "));
}

#[test]
fn format_activate_project_ro_with_workspace() {
    let result = json!({
        "status": "ok",
        "project": "sub-lib",
        "project_root": "/home/user/mono/sub-lib",
        "read_only": true,
        "memories": [],
        "index": {"status": "indexed"},
        "workspace": [
            {"id": "main", "root": ".", "languages": ["rust"]},
            {"id": "sub-lib", "root": "libs/sub-lib", "languages": ["rust"]},
        ],
        "hint": "Browsing sub-lib (read-only)."
    });
    let compact = format_activate_project(&result);
    assert_eq!(
        compact,
        "activated · sub-lib (ro) · 0 memories · index: indexed · 2 workspace projects"
    );
}

#[test]
fn format_activate_project_with_auto_libs() {
    let result = json!({
        "status": "ok",
        "project": "web",
        "project_root": "/home/user/web",
        "read_only": false,
        "memories": ["arch"],
        "index": {"status": "not_indexed"},
        "auto_registered_libs": {"count": 12, "without_source": 3},
        "hint": "CWD: ..."
    });
    let compact = format_activate_project(&result);
    assert_eq!(compact, "activated · web (rw) · 1 memories · index: not_indexed · auto-registered 12 libs (3 without source)");
}

#[test]
fn format_activate_project_auto_libs_all_with_source() {
    let result = json!({
        "status": "ok",
        "project": "app",
        "project_root": "/home/user/app",
        "read_only": false,
        "memories": [],
        "index": {"status": "indexed"},
        "auto_registered_libs": {"count": 5, "without_source": 0},
        "hint": "CWD: ..."
    });
    let compact = format_activate_project(&result);
    assert_eq!(
        compact,
        "activated · app (rw) · 0 memories · index: indexed · auto-registered 5 libs"
    );
}

#[tokio::test]
async fn activate_project_rw_includes_security_fields() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    // A `root` profile must be surfaced on activation — it disables every
    // path/command gate, so the agent needs to know the sandbox is off.
    std::fs::write(
        dir.path().join(".codescout/project.toml"),
        "[project]\nname = \"test\"\n\n[security]\nprofile = \"root\"\n",
    )
    .unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = ActivateProject
        .call(
            json!({"path": dir.path().to_str().unwrap(), "read_only": false}),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(result["status"], "ok");
    assert_eq!(
        result["security_profile"], "root",
        "RW + root profile should surface security_profile"
    );
    assert!(
        result["shell_enabled"].is_null(),
        "shell_enabled is no longer reported"
    );
}

#[tokio::test]
async fn activate_project_rw_default_omits_security_profile() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    // Default (sandboxed) profile is the common case — it carries no signal,
    // so the activation card omits security_profile entirely.
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = ActivateProject
        .call(
            json!({"path": dir.path().to_str().unwrap(), "read_only": false}),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(result["status"], "ok");
    assert!(
        result["security_profile"].is_null(),
        "RW + default profile should omit security_profile"
    );
    assert!(
        result["shell_enabled"].is_null(),
        "shell_enabled is no longer reported"
    );
}

#[tokio::test]
async fn activate_project_ro_excludes_security_fields() {
    let home = tempdir().unwrap();
    let other = tempdir().unwrap();
    std::fs::create_dir_all(home.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(other.path().join(".codescout")).unwrap();
    // Start with a home project (always RW)
    let ctx = ToolContext {
        agent: Agent::new(Some(home.path().to_path_buf())).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    // Now activate another project as RO
    let result = ActivateProject
        .call(
            json!({"path": other.path().to_str().unwrap(), "read_only": true}),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(result["status"], "ok");
    assert!(
        result["security_profile"].is_null(),
        "RO should not include security_profile"
    );
    assert!(
        result["shell_enabled"].is_null(),
        "RO should not include shell_enabled"
    );
}

#[tokio::test]
async fn activate_project_includes_memories_and_index() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = ActivateProject
        .call(json!({"path": dir.path().to_str().unwrap()}), &ctx)
        .await
        .unwrap();
    assert!(
        result["memories"].is_array(),
        "should include memories array"
    );
    assert!(result["index"].is_object(), "should include index object");
    assert!(
        result["index"]["status"].is_string(),
        "index should have status"
    );
}

#[tokio::test]
async fn activate_project_names_top_level_memories_and_counts_namespaces() {
    let dir = tempdir().unwrap();
    let mem = dir.path().join(".codescout").join("memories");
    std::fs::create_dir_all(mem.join("research")).unwrap();
    std::fs::write(mem.join("architecture.md"), "# Architecture\n").unwrap();
    std::fs::write(mem.join("research").join("a.md"), "# A\n").unwrap();
    std::fs::write(mem.join("research").join("b.md"), "# B\n").unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = ActivateProject
        .call(json!({"path": dir.path().to_str().unwrap()}), &ctx)
        .await
        .unwrap();
    assert_eq!(result["memories"], json!(["architecture"]), "{result:#}");
    assert_eq!(
        result["memory_namespaces"],
        json!({"research": 2}),
        "{result:#}"
    );
    assert!(
        format_activate_project(&result).contains("· 3 memories ·"),
        "the compact count covers every topic: {}",
        format_activate_project(&result)
    );
}

#[tokio::test]
async fn activate_project_rw_hint_promotes_project_status() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = ActivateProject
        .call(
            json!({"path": dir.path().to_str().unwrap(), "read_only": false}),
            &ctx,
        )
        .await
        .unwrap();
    let hint = result["hint"].as_str().unwrap();
    assert!(
        hint.contains("workspace(action='status')"),
        "RW hint should promote workspace status, got: {hint}"
    );
}

#[tokio::test]
async fn activate_project_single_project_no_workspace() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = ActivateProject
        .call(json!({"path": dir.path().to_str().unwrap()}), &ctx)
        .await
        .unwrap();
    assert!(
        result["workspace"].is_null(),
        "single-project should have null workspace"
    );
}

#[tokio::test]
async fn activate_project_focus_switch_returns_full_response() {
    let dir = tempdir().unwrap();
    let root = dir.path().to_path_buf();

    // Create a sub-project
    let sub = root.join("packages").join("api");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(
        sub.join("package.json"),
        r#"{"name":"api","scripts":{"build":"tsc"}}"#,
    )
    .unwrap();

    let ctx = ToolContext {
        agent: Agent::new(Some(root)).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // Focus-switch by ID
    let result = ActivateProject
        .call(json!({"path": "api"}), &ctx)
        .await
        .unwrap();

    assert_eq!(result["status"], "ok");
    assert!(result["project"].is_string(), "should have project name");
    assert!(result["languages"].is_array(), "should have languages");
    assert!(result["memories"].is_array(), "should have memories");
    assert!(result["index"].is_object(), "should have index");
    assert!(!result["read_only"].is_null(), "should have read_only");
}

#[tokio::test]
async fn activate_project_workspace_includes_depends_on() {
    let dir = tempdir().unwrap();
    let root = dir.path().to_path_buf();

    let sub_a = root.join("packages").join("core");
    let sub_b = root.join("packages").join("web");
    std::fs::create_dir_all(&sub_a).unwrap();
    std::fs::create_dir_all(&sub_b).unwrap();
    std::fs::write(
        sub_a.join("package.json"),
        r#"{"name":"core","scripts":{"build":"tsc"}}"#,
    )
    .unwrap();
    std::fs::write(
        sub_b.join("package.json"),
        r#"{"name":"web","scripts":{"build":"tsc"}}"#,
    )
    .unwrap();

    let ctx = ToolContext {
        agent: Agent::new(Some(root)).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = ActivateProject
        .call(json!({"path": dir.path().to_str().unwrap()}), &ctx)
        .await
        .unwrap();

    if let Some(ws) = result["workspace"].as_array() {
        for entry in ws {
            assert!(
                entry["depends_on"].is_array(),
                "each workspace entry should have depends_on"
            );
        }
    }
}

#[tokio::test]
#[ignore = "read-only activation is off until the 2026-12-12 review: re-enable when AgentInner::resolve_read_only is restored"]
async fn activate_project_ro_hint_warns_switch_back() {
    let home = tempdir().unwrap();
    let other = tempdir().unwrap();
    std::fs::create_dir_all(home.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(other.path().join(".codescout")).unwrap();

    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // Activate home first
    ActivateProject
        .call(json!({"path": home.path().to_str().unwrap()}), &ctx)
        .await
        .unwrap();

    // Activate other as RO
    let result = ActivateProject
        .call(
            json!({"path": other.path().to_str().unwrap(), "read_only": true}),
            &ctx,
        )
        .await
        .unwrap();

    let hint = result["hint"].as_str().unwrap();
    assert!(
        hint.contains("remember to workspace"),
        "RO hint should warn about switching back, got: {hint}"
    );
    assert!(
        hint.contains("read-only"),
        "RO hint should mention read-only, got: {hint}"
    );
}

#[test]
fn activate_project_auto_libs_is_summary_not_array() {
    let result = json!({
        "status": "ok",
        "project": "test",
        "project_root": "/tmp/test",
        "read_only": false,
        "memories": [],
        "index": {"status": "not_indexed"},
        "auto_registered_libs": {"count": 5, "without_source": 2},
    });
    assert!(result["auto_registered_libs"].is_object());
    assert_eq!(result["auto_registered_libs"]["count"], 5);
    assert_eq!(result["auto_registered_libs"]["without_source"], 2);
}

#[tokio::test]
async fn activate_project_memories_graceful_on_error() {
    // A project with no .codescout dir should still activate with memories: []
    let dir = tempdir().unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = ActivateProject
        .call(json!({"path": dir.path().to_str().unwrap()}), &ctx)
        .await
        .unwrap();
    let memories = result["memories"].as_array().unwrap();
    assert!(
        memories.is_empty(),
        "empty project should have empty memories array"
    );
}

#[tokio::test]
async fn workspace_action_activate_dispatches_to_activate_project() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = Workspace
        .call(
            json!({
                "action": "activate",
                "path": dir.path().to_str().unwrap(),
                "read_only": false,
            }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(result["status"], "ok");
    assert!(result.get("project_hints").is_some());
}

#[tokio::test]
async fn workspace_action_status_dispatches_to_project_status() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    ActivateProject
        .call(json!({ "path": dir.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    let result = Workspace
        .call(json!({ "action": "status" }), &ctx)
        .await
        .unwrap();
    assert!(result["project_root"].is_string());
    assert!(result["languages"].is_array());
    assert!(result["index"].is_object());
}

#[tokio::test]
async fn workspace_action_list_projects_returns_workspace_field() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    ActivateProject
        .call(json!({ "path": dir.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    let result = Workspace
        .call(json!({ "action": "list_projects" }), &ctx)
        .await
        .unwrap();
    // The result must contain the "workspace" key (value may be null when no
    // workspace.toml is present — that's still a successful list_projects call).
    assert!(result.as_object().unwrap().contains_key("workspace"));
    // And no other fields should leak through.
    assert_eq!(result.as_object().unwrap().len(), 1);
}

#[tokio::test]
async fn workspace_action_unknown_errors() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let err = Workspace
        .call(json!({ "action": "wat" }), &ctx)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("unknown workspace action"),
        "expected unknown action error, got: {err}"
    );
}

#[tokio::test]
async fn workspace_post_compact_without_action_infers_status() {
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    // post_compact=true without action should infer action='status' and flush LSP
    let result = Workspace
        .call(json!({ "post_compact": true }), &ctx)
        .await
        .unwrap();
    assert_eq!(result["flushed"], json!(true), "expected flushed:true");
    assert!(result["hint"].is_string(), "expected hint string");
    assert!(
        result.get("project_root").is_none(),
        "compact flush must not include status fields"
    );

    // missing action without post_compact must still error
    let err = Workspace.call(json!({}), &ctx).await.unwrap_err();
    assert!(
        err.to_string().contains("workspace requires 'action'"),
        "expected missing-action error, got: {err}"
    );
}

/// An agent that guesses `action="post_compact"` means the flag; the call does what it meant.
#[tokio::test]
async fn workspace_action_post_compact_means_the_flag() {
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = Workspace
        .call(json!({ "action": "post_compact" }), &ctx)
        .await
        .unwrap();
    assert_eq!(result["flushed"], json!(true), "expected flushed:true");
    assert!(
        result.get("project_root").is_none(),
        "compact flush must not include status fields"
    );
    // The call says what it understood, so the agent learns the documented form.
    let note = result["corrections"]["action"]
        .as_str()
        .unwrap_or_else(|| panic!("expected corrections.action note: {result}"));
    assert!(
        note.contains("post_compact=true"),
        "the note must name the documented form: {note}"
    );

    // ... and the note survives the render path the agent actually reads.
    let blocks = Workspace
        .call_content(json!({ "action": "post_compact" }), &ctx)
        .await
        .unwrap();
    let first = blocks[0]
        .as_text()
        .expect("first block is text")
        .text
        .clone();
    let v: Value = serde_json::from_str(&first)
        .unwrap_or_else(|e| panic!("workspace post_compact renders as JSON: {e}: {first}"));
    assert!(
        v["corrections"]["action"].is_string(),
        "corrections.action must reach the caller: {first}"
    );

    // The documented form carries no correction.
    let plain = Workspace
        .call(json!({ "post_compact": true }), &ctx)
        .await
        .unwrap();
    assert!(
        plain.get("corrections").is_none(),
        "no correction for the documented form: {plain}"
    );
}

#[tokio::test]
async fn activation_response_includes_stale_warning_when_no_stored_version() {
    // No project.toml → onboarding_version = None → stale
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = ActivateProject
        .call(json!({ "path": dir.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    let stale = &result["system_prompt_stale"];
    assert!(
        stale.is_object(),
        "system_prompt_stale missing; got: {result}"
    );
    assert!(
        stale["stored_version"].is_null(),
        "stored_version should be null for None"
    );
    assert_eq!(
        stale["current_version"].as_u64().unwrap(),
        crate::tools::onboarding::ONBOARDING_VERSION as u64
    );
    assert!(
        stale["action"].as_str().unwrap().contains("refresh_prompt"),
        "action should mention refresh_prompt"
    );
}

#[tokio::test]
async fn activation_response_emits_legacy_index_when_db_present() {
    let dir = tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(root.join(".codescout/embeddings")).unwrap();
    let legacy_db = root.join(".codescout/embeddings/project.db");
    std::fs::write(&legacy_db, b"-- sqlite placeholder").unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = ActivateProject
        .call(json!({ "path": root.to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    let legacy = &result["legacy_semantic_index"];
    assert!(
        legacy.is_object(),
        "expected legacy_semantic_index field; got: {result}"
    );
    assert_eq!(
        legacy["path"].as_str().unwrap(),
        crate::util::fs::to_forward_slash(&legacy_db)
    );
    assert!(legacy["hint"]
        .as_str()
        .unwrap()
        .contains("migrate-memories"));
}

#[tokio::test]
async fn activation_response_omits_legacy_index_when_db_absent() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = ActivateProject
        .call(json!({ "path": dir.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    assert!(
        result["legacy_semantic_index"].is_null(),
        "expected no legacy_semantic_index when db absent; got: {result}"
    );
}

#[tokio::test]
async fn activation_response_no_stale_warning_when_version_current() {
    let dir = tempdir().unwrap();
    let cs_dir = dir.path().join(".codescout");
    std::fs::create_dir_all(&cs_dir).unwrap();
    // Write project.toml with current onboarding version
    std::fs::write(
        cs_dir.join("project.toml"),
        format!(
            "[project]\nname = \"test\"\nlanguages = []\nonboarding_version = {}\n",
            crate::tools::onboarding::ONBOARDING_VERSION
        ),
    )
    .unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = ActivateProject
        .call(json!({ "path": dir.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    assert!(
        result["system_prompt_stale"].is_null(),
        "system_prompt_stale should be absent; got: {result}"
    );
}

#[tokio::test]
async fn activation_response_includes_stale_warning_when_version_outdated() {
    let dir = tempdir().unwrap();
    let cs_dir = dir.path().join(".codescout");
    std::fs::create_dir_all(&cs_dir).unwrap();
    // Write project.toml with an outdated onboarding version
    std::fs::write(
        cs_dir.join("project.toml"),
        format!(
            "[project]\nname = \"test\"\nlanguages = []\nonboarding_version = {}\n",
            crate::tools::onboarding::ONBOARDING_VERSION.saturating_sub(1)
        ),
    )
    .unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let result = ActivateProject
        .call(json!({ "path": dir.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    let stale = &result["system_prompt_stale"];
    assert!(
        stale.is_object(),
        "system_prompt_stale missing; got: {result}"
    );
    assert_eq!(
        stale["stored_version"].as_u64().unwrap(),
        crate::tools::onboarding::ONBOARDING_VERSION.saturating_sub(1) as u64,
        "stored_version should reflect the outdated version"
    );
    assert_eq!(
        stale["current_version"].as_u64().unwrap(),
        crate::tools::onboarding::ONBOARDING_VERSION as u64
    );
}

#[test]
fn format_activate_project_prepends_warning_when_stale() {
    let result = json!({
        "status": "ok",
        "project": "my-project",
        "project_root": "/home/user/my-project",
        "read_only": false,
        "memories": ["arch"],
        "index": {"status": "not_indexed"},
        "system_prompt_stale": {
            "stored_version": 20,
            "current_version": 23,
            "action": "Run onboarding(refresh_prompt=true) — tool names or signatures have changed."
        },
        "hint": "CWD: /home/user/my-project"
    });
    let compact = format_activate_project(&result);
    assert!(
        compact.starts_with("⚠ SYSTEM PROMPT STALE (v20 → v23):"),
        "compact should start with stale warning but was: {compact}"
    );
    assert!(
        compact.contains("activated · my-project (rw)"),
        "compact should still contain activation summary but was: {compact}"
    );

    // The remedy must name a call form the tool ACCEPTS. `onboarding`'s schema
    // declares `force` and `refresh_prompt` (a boolean) and no `action` parameter
    // at all, so `action="refresh_prompt"` leaves `refresh_prompt` absent — false —
    // and falls through to the already-onboarded path, which then instructs the
    // real form. The caller recovers on a second round trip having been told to do
    // the wrong thing once.
    //
    // This half of the banner was untested by construction: the two assertions
    // above stop one character before the remedy, so nothing reached the call form.
    // Asserted as SHAPE rather than as a pinned sentence — pinning the prose reds
    // on every rewording and would rightly be deleted, while these two red exactly
    // on the regression that happened and survive any rewrite that keeps the form
    // callable.
    assert!(
        compact.contains("refresh_prompt=true"),
        "the banner must name the call form the tool accepts; got: {compact}"
    );
    assert!(
        !compact.contains("action=\""),
        "the banner must not name an `action` parameter — onboarding declares none; \
         got: {compact}"
    );
}

#[test]
fn format_activate_project_no_warning_when_current() {
    let result = json!({
        "status": "ok",
        "project": "my-project",
        "project_root": "/home/user/my-project",
        "read_only": false,
        "memories": ["arch"],
        "index": {"status": "not_indexed"},
        "hint": "CWD: /home/user/my-project"
    });
    let compact = format_activate_project(&result);
    assert!(
        !compact.contains("STALE"),
        "no stale warning expected but was: {compact}"
    );
    assert_eq!(
        compact,
        "activated · my-project (rw) · 1 memories · index: not_indexed"
    );
}

#[test]
fn format_activate_project_prepends_warning_with_none_stored_version() {
    let result = json!({
        "status": "ok",
        "project": "my-project",
        "project_root": "/home/user/my-project",
        "read_only": false,
        "memories": [],
        "index": {"status": "not_indexed"},
        "system_prompt_stale": {
            "stored_version": null,
            "current_version": 23,
            "action": "Run onboarding(refresh_prompt=true) — tool names or signatures have changed."
        },
        "hint": "CWD: /home/user/my-project"
    });
    let compact = format_activate_project(&result);
    assert!(
        compact.starts_with("⚠ SYSTEM PROMPT STALE (none → v23):"),
        "should show 'none' not 'v0' for null stored_version; got: {compact}"
    );
}

/// The index-status cache state machine, exercised without touching the network.
///
/// This used to drive step 1 through a real probe and assert it completed, on the
/// unstated premise that "the stack is offline in tests => false, fast". That premise
/// is false in the shipped configuration: `cargo rb` compiles `server-stack`, and with
/// a reachable Qdrant the probe does real work. It then failed for a real reason (the
/// probe enumerated the whole corpus — see
/// `docs/issues/archive/2026-08-08-index-probe-scrolls-the-whole-corpus-to-answer-a-yes-no.md`),
/// and after that fix it still failed under full-suite load, because "a network round
/// trip finishes inside two seconds" is not a property a unit test controls.
///
/// What this test is actually about is the cache logic, so it drives that directly:
/// `resolve_first_probe` is already a pure function over the probe outcome.
#[tokio::test]
#[serial_test::serial]
async fn index_status_cache_serves_stale_then_refreshes() {
    // Unique key so the process-global cache can't collide across tests.
    let pid = format!("cache-sandwich-{}", std::process::id());
    super::index_status_remove(&pid);

    // 1. A completed probe is cached, definitively.
    assert!(!super::resolve_first_probe(&pid, Some(false)));
    assert_eq!(super::index_status_get(&pid), Some(false));

    // 1b. A timed-out probe reports false but must NOT be cached, so the next
    //     activation re-probes instead of serving a poisoned negative. This is the
    //     branch the old test reached by accident and misread as a failure.
    super::index_status_remove(&pid);
    assert!(!super::resolve_first_probe(&pid, None));
    assert_eq!(
        super::index_status_get(&pid),
        None,
        "a timeout must not cache"
    );

    // 2. Assert-STALE: seed true; the cached value is returned on a cache hit without
    //    an eager re-probe. Regression step — fails if the cache is ever bypassed.
    super::index_status_put(&pid, true);
    assert!(super::check_has_index_cached(&pid, &std::env::temp_dir()).await);

    // 3. Invalidate: the entry is gone, so the next call would re-probe.
    super::index_status_remove(&pid);
    assert_eq!(super::index_status_get(&pid), None);
}
#[test]
fn first_probe_timeout_is_not_cached() {
    // A first-probe TIMEOUT (None) must NOT be cached as a definitive
    // `false` — caching it poisons the session cache and reports
    // not_indexed for a fully queryable index until a later refresh lands.
    // A COMPLETED probe (Some) is still cached.
    let pid = "test-first-probe-timeout-not-cached";
    super::index_status_remove(pid);

    // Timed-out probe: returns false for this call but leaves the cache
    // empty so the next activation re-probes.
    assert!(!super::resolve_first_probe(pid, None));
    assert_eq!(
        super::index_status_get(pid),
        None,
        "a timed-out first probe must NOT be cached"
    );

    // Completed probe: cached.
    assert!(super::resolve_first_probe(pid, Some(true)));
    assert_eq!(super::index_status_get(pid), Some(true));

    super::index_status_remove(pid);
}

#[test]
fn refresh_in_flight_guard_is_exclusive_per_project() {
    let pid = format!("refresh-guard-{}", std::process::id());
    assert!(super::refresh_begin(&pid), "first acquire must succeed");
    assert!(
        !super::refresh_begin(&pid),
        "second acquire while in flight must fail"
    );
    super::refresh_end(&pid);
    assert!(super::refresh_begin(&pid), "acquire after end must succeed");
    super::refresh_end(&pid);
}
#[tokio::test]
async fn workspace_activate_injects_bootstrap_guide_body_v2() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let blocks = Workspace
        .call_content(
            json!({ "action": "activate", "path": dir.path().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(
        blocks.len(),
        2,
        "first workspace(activate) must append the bootstrap guide body block, got {}",
        blocks.len()
    );
    let second = blocks[1].as_text().expect("second block must be text");
    assert!(
        second
            .text
            .contains("<!-- auto-injected get_guide('project-activation-bootstrap')"),
        "second block missing the auto-inject opening marker"
    );
}

/// `workspace(activate)`'s `memories` array and `memory(action="list", project_id=…)`
/// must describe the same directory. For a SUB-project they did not.
///
/// `activate` read `<sub_root>/.codescout/memories` via `MemoryStore::open(p.root)`,
/// while every branch of the live `memory` tool routes through
/// `Workspace::memory_dir_for_project`, which puts a non-root project's memories at
/// `<workspace_root>/.codescout/projects/<id>/memories`. The two paths coincide only
/// when `relative_root == "."`, which is why a single-project repo never reproduced it
/// and why two earlier verify-open passes on the home project could not clear the bug.
///
/// The WRITE path settles which location is canonical, and it was never in doubt:
/// `memory(action="write")` stores through `resolve_memory_dir`, so the per-project
/// tree is where data actually lands — 53 git-tracked files across 9 directories on
/// this repo when this was fixed. The reader was the outlier, so the readers move.
/// No migration.
///
/// The last assertion covers the side effect rather than the symptom: `MemoryStore`
/// creates its directory on open, so the old reader did not merely miss the memories,
/// it materialised an empty `<sub_root>/.codescout/memories` on the way past — leaving
/// a directory that looks like an empty memory set for a project that holds topics.
///
/// docs/issues/archive/2026-07-07-memory-tool-hides-project-memories-after-workspace-activate.md
#[tokio::test]
async fn activating_a_sub_project_lists_the_memories_the_memory_tool_writes() {
    let dir = tempdir().unwrap();
    let root = dir.path();

    std::fs::write(root.join("build.gradle.kts"), "").unwrap();
    let svc = root.join("svc");
    std::fs::create_dir_all(&svc).unwrap();
    std::fs::write(svc.join("package.json"), r#"{"scripts":{"build":"tsc"}}"#).unwrap();

    let codescout = root.join(".codescout");
    std::fs::create_dir_all(&codescout).unwrap();
    std::fs::write(
        codescout.join("workspace.toml"),
        r#"
[workspace]
name = "test"

[[project]]
id = "test"
root = "."
languages = ["kotlin"]

[[project]]
id = "svc"
root = "svc"
languages = ["typescript"]
"#,
    )
    .unwrap();
    std::fs::write(
        codescout.join("project.toml"),
        "[project]\nname = \"test\"\nlanguages = [\"kotlin\"]\n",
    )
    .unwrap();

    // Exactly where memory(action="write", project_id="svc") puts a topic.
    // Deliberately NOT svc/.codescout/memories — that is the path under test.
    let per_project = codescout.join("projects").join("svc").join("memories");
    std::fs::create_dir_all(&per_project).unwrap();
    std::fs::write(per_project.join("architecture.md"), "# Arch").unwrap();

    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let activated = ActivateProject
        .call(json!({ "path": "svc" }), &ctx)
        .await
        .unwrap();
    let listed = crate::tools::memory::Memory
        .call(json!({ "action": "list", "project_id": "svc" }), &ctx)
        .await
        .unwrap();

    assert_eq!(
        activated["memories"],
        json!(["architecture"]),
        "activate must report the sub-project's real memory set: {activated:?}"
    );
    assert_eq!(
        activated["memories"], listed["topics"],
        "the two surfaces must describe one directory — a caller told 0 by one and 1 \
         by the other cannot tell which is lying: activate={:?} memory={:?}",
        activated["memories"], listed["topics"]
    );
    assert!(
        !svc.join(".codescout").join("memories").exists(),
        "reading the wrong path also CREATED it — MemoryStore makes its directory on \
         open, so the miss leaves behind an empty dir that looks like an empty memory set"
    );
}

/// The sibling test above covers the bare-id route; this one covers the PATH route.
/// `ActivateProject` takes the focus-switch branch when `path` names a member of the
/// current workspace — by bare id, or by a path resolving to that project's root.
///
/// Before the fix an absolute path fell through to root resolution and built a
/// STANDALONE workspace at the target, where the sub-project is its own root, so
/// memories resolved to `<sub_root>/.codescout/memories` — the directory nothing
/// writes to for a workspace member. The response carried no `workspace` array at
/// all, which was the tell.
///
/// No reader could repair it downstream: `Agent::activate` calls
/// `inner.workspaces.clear()`, so the parent workspace and its per-project tree are
/// gone before any reader runs. That is why the read-union shipped for the id route
/// (`020ea69a`) does not reach here, and why this needed a dispatch change.
///
/// The costs this fix was deferred on were re-measured before it landed, and one was
/// wrong: `read_only` does NOT move — `Agent::activate` and
/// `activate_within_workspace` derive it with the same `explicit > home > read-only`
/// match. Nor does the "a path is how you browse a foreign repo" argument apply: a
/// foreign repo is by definition not a member of the loaded workspace and cannot
/// match this branch. What does move is residency and the response shape, both
/// pinned by the assertions below.
///
/// docs/issues/archive/2026-08-27-activate-by-path-bypasses-workspace-memory-resolution.md
#[tokio::test]
#[ignore = "read-only activation is off until the 2026-12-12 review: re-enable when AgentInner::resolve_read_only is restored"]
async fn activating_a_sub_project_by_path_lists_the_same_memories() {
    let dir = tempdir().unwrap();
    let root = dir.path();

    std::fs::write(root.join("build.gradle.kts"), "").unwrap();
    let svc = root.join("svc");
    std::fs::create_dir_all(&svc).unwrap();
    std::fs::write(svc.join("package.json"), r#"{"scripts":{"build":"tsc"}}"#).unwrap();

    let codescout = root.join(".codescout");
    std::fs::create_dir_all(&codescout).unwrap();
    std::fs::write(
        codescout.join("workspace.toml"),
        r#"
[workspace]
name = "test"

[[project]]
id = "test"
root = "."
languages = ["kotlin"]

[[project]]
id = "svc"
root = "svc"
languages = ["typescript"]
"#,
    )
    .unwrap();
    std::fs::write(
        codescout.join("project.toml"),
        "[project]\nname = \"test\"\nlanguages = [\"kotlin\"]\n",
    )
    .unwrap();

    let per_project = codescout.join("projects").join("svc").join("memories");
    std::fs::create_dir_all(&per_project).unwrap();
    std::fs::write(per_project.join("architecture.md"), "# Arch").unwrap();

    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let activated = ActivateProject
        .call(json!({ "path": svc.to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    assert_eq!(
        activated["memories"],
        json!(["architecture"]),
        "by-path activation must resolve the same memory set as by-id: {activated:?}"
    );
    // The two things that DO move, pinned so a later change cannot quietly undo the
    // dispatch while leaving the memory assertion satisfied some other way.
    assert!(
        activated["workspace"].is_array(),
        "the response must now carry the parent topology — its absence was the tell \
         that a standalone workspace had been built: {activated:?}"
    );
    assert_eq!(
        activated["read_only"],
        json!(true),
        "read_only must NOT move: both paths derive it with the same \
         `explicit > home > read-only` match, and the deferral claimed otherwise. \
         Got: {activated:?}"
    );
}

/// Negative control for the test above: a path that is NOT a member of the current
/// workspace must still build a standalone workspace.
///
/// Without this, a dispatch that routed EVERY path into `activate_within_workspace`
/// would satisfy the sibling test while destroying the excursion semantics the
/// read-only hint assumes — "Browsing X (read-only) … remember to activate the parent
/// when done" reads as a trip out, not a focus switch. It is also the assertion behind
/// the claim that this fix leaves foreign-repo browsing untouched.
#[tokio::test]
async fn activating_a_non_member_path_still_builds_a_standalone_workspace() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("build.gradle.kts"), "").unwrap();
    let svc = root.join("svc");
    std::fs::create_dir_all(&svc).unwrap();
    std::fs::write(svc.join("package.json"), r#"{"scripts":{"build":"tsc"}}"#).unwrap();

    let codescout = root.join(".codescout");
    std::fs::create_dir_all(&codescout).unwrap();
    std::fs::write(
        codescout.join("workspace.toml"),
        r#"
[workspace]
name = "test"

[[project]]
id = "test"
root = "."
languages = ["kotlin"]

[[project]]
id = "svc"
root = "svc"
languages = ["typescript"]
"#,
    )
    .unwrap();
    std::fs::write(
        codescout.join("project.toml"),
        "[project]\nname = \"test\"\nlanguages = [\"kotlin\"]\n",
    )
    .unwrap();

    // A wholly separate repo — no relation to the workspace above.
    let outside = tempdir().unwrap();
    std::fs::write(
        outside.path().join("Cargo.toml"),
        "[package]\nname = \"x\"\n",
    )
    .unwrap();

    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let activated = ActivateProject
        .call(json!({ "path": outside.path().to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    assert_eq!(
        activated["project_root"],
        json!(crate::util::fs::to_forward_slash(
            &outside.path().canonicalize().unwrap()
        )),
        "a non-member path must activate the target itself: {activated:?}"
    );
    assert!(
        activated["hint"]
            .as_str()
            .unwrap_or_default()
            .contains("remember to workspace"),
        "the excursion hint must survive — this is the browse-a-foreign-repo path: \
         {activated:?}"
    );
}

/// The workspace ROOT addressed by absolute path must keep taking FULL activation,
/// not the new focus-switch branch.
///
/// This pins the one exclusion in that branch's filter, and it exists because the
/// exclusion was otherwise unfalsifiable: removing it left all 4466 lib tests green.
/// A guard nothing can fail is not a guard, so here is the thing it protects.
///
/// "Return home by absolute path" is the commonest activate call there is, and full
/// activation is what re-arms the guide ledger (`config/mod.rs`: with no rendezvous
/// the ledger is cleared outright, because a `/clear` is otherwise invisible to the
/// server). Routing the root through the focus-switch early return would skip that
/// silently, starving a fresh conversation of every guide the previous one had
/// already seen — a failure with no error and no wrong number, just guidance that
/// never arrives.
///
/// There is also nothing to gain: the root project's two memory layouts coincide by
/// construction (`memory_dir_for_project` returns `<ws>/.codescout/memories` for
/// `relative_root == "."`), so the bug this branch fixes cannot occur for it.
///
/// docs/issues/archive/2026-08-27-activate-by-path-bypasses-workspace-memory-resolution.md
#[tokio::test]
async fn activating_the_workspace_root_by_path_still_takes_full_activation() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("build.gradle.kts"), "").unwrap();
    let svc = root.join("svc");
    std::fs::create_dir_all(&svc).unwrap();
    std::fs::write(svc.join("package.json"), r#"{"scripts":{"build":"tsc"}}"#).unwrap();

    let codescout = root.join(".codescout");
    std::fs::create_dir_all(&codescout).unwrap();
    std::fs::write(
        codescout.join("workspace.toml"),
        r#"
[workspace]
name = "test"

[[project]]
id = "test"
root = "."
languages = ["kotlin"]

[[project]]
id = "svc"
root = "svc"
languages = ["typescript"]
"#,
    )
    .unwrap();
    std::fs::write(
        codescout.join("project.toml"),
        "[project]\nname = \"test\"\nlanguages = [\"kotlin\"]\n",
    )
    .unwrap();

    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // Seed the ledger. Only the full-activation path clears it.
    ctx.guide_hints_emitted
        .lock()
        .insert("librarian".to_string());
    assert!(
        ctx.guide_hints_emitted.lock().contains("librarian"),
        "precondition: the ledger is seeded"
    );

    ActivateProject
        .call(
            json!({ "path": root.canonicalize().unwrap().to_str().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        !ctx.guide_hints_emitted.lock().contains("librarian"),
        "the workspace root by path must take FULL activation, which re-arms the \
         guide ledger. A surviving entry means it took the focus-switch early \
         return, which never touches the ledger — so a fresh conversation would \
         silently never receive guides the previous one had consumed."
    );
}

/// `workspace(activate)`'s `memories` array reports the UNION of a sub-project's
/// two memory layouts, and `memory(action="list")` returns the same set.
///
/// The sibling fix above moved `activate`'s reader onto the write path, which made
/// the two surfaces agree. But for a project whose memories live project-local it
/// made them agree at ZERO — and the pre-fix contradiction had at least been a
/// signal that memories existed on disk. Measured 2026-08-27 across two real
/// workspaces on one machine: one held 53 memories project-local and 0 in the
/// workspace tree, the other 42 in the workspace tree and none project-local.
/// Neither layout is debris, so reads union both and writes are left untouched —
/// no file moves, none is untracked, no write lands anywhere new.
///
/// The last assertion is the one that keeps this honest: agreement is cheap to
/// fake by making both surfaces equally blind, so the test pins the COUNT too.
///
/// docs/issues/archive/2026-07-07-memory-tool-hides-project-memories-after-workspace-activate.md
#[tokio::test]
async fn activating_a_sub_project_reports_the_union_of_both_memory_layouts() {
    let dir = tempdir().unwrap();
    let root = dir.path();

    std::fs::write(root.join("build.gradle.kts"), "").unwrap();
    let svc = root.join("svc");
    std::fs::create_dir_all(&svc).unwrap();
    std::fs::write(svc.join("package.json"), r#"{"scripts":{"build":"tsc"}}"#).unwrap();

    let codescout = root.join(".codescout");
    std::fs::create_dir_all(&codescout).unwrap();
    std::fs::write(
        codescout.join("workspace.toml"),
        r#"
[workspace]
name = "test"

[[project]]
id = "test"
root = "."
languages = ["kotlin"]

[[project]]
id = "svc"
root = "svc"
languages = ["typescript"]
"#,
    )
    .unwrap();
    std::fs::write(
        codescout.join("project.toml"),
        "[project]\nname = \"test\"\nlanguages = [\"kotlin\"]\n",
    )
    .unwrap();

    // One topic in each layout. Before the union, `activate` and `memory(list)`
    // agreed on the workspace-tree one alone and reported the project-local one
    // as not existing.
    let per_project = codescout.join("projects").join("svc").join("memories");
    std::fs::create_dir_all(&per_project).unwrap();
    std::fs::write(per_project.join("architecture.md"), "# Arch").unwrap();
    let project_local = svc.join(".codescout").join("memories");
    std::fs::create_dir_all(&project_local).unwrap();
    std::fs::write(project_local.join("conventions.md"), "# Conv").unwrap();

    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let activated = ActivateProject
        .call(json!({ "path": "svc" }), &ctx)
        .await
        .unwrap();
    let listed = crate::tools::memory::Memory
        .call(json!({ "action": "list", "project_id": "svc" }), &ctx)
        .await
        .unwrap();

    assert_eq!(
        activated["memories"],
        json!(["architecture", "conventions"]),
        "activate must report both layouts, not whichever one its reader happens \
         to resolve: {activated:?}"
    );
    assert_eq!(
        activated["memories"], listed["topics"],
        "the two surfaces must describe the same set: activate={:?} memory={:?}",
        activated["memories"], listed["topics"]
    );
    assert_eq!(
        activated["memories"].as_array().map(Vec::len),
        Some(2),
        "agreement at the wrong count is the failure this replaced — both surfaces \
         blind in the same direction still agree: {activated:?}"
    );
}

/// The `## Project Status` block appended to tool responses must report the same
/// memory set as the activation JSON it rides beside.
///
/// `Agent::project_status` is a FOURTH reader of a project's memories, after
/// `activate`'s array, `memory(action="list")` and `p.memory` itself — and it was
/// the one left behind. Caught live rather than by test: activating
/// `eduplanner-ui` returned a JSON `memories` array of twelve with
/// "**Memories:** None yet — run `onboarding` to create project memories"
/// rendered directly underneath it, in the same message. The unit tests could not
/// see it because they assert on `.call()`'s `Value`, and this block is appended
/// by the server around it.
///
/// docs/issues/archive/2026-07-07-memory-tool-hides-project-memories-after-workspace-activate.md
#[tokio::test]
async fn the_project_status_block_reports_the_same_memories_as_activation() {
    let dir = tempdir().unwrap();
    let root = dir.path();

    std::fs::write(root.join("build.gradle.kts"), "").unwrap();
    let svc = root.join("svc");
    std::fs::create_dir_all(&svc).unwrap();
    std::fs::write(svc.join("package.json"), r#"{"scripts":{"build":"tsc"}}"#).unwrap();

    let codescout = root.join(".codescout");
    std::fs::create_dir_all(&codescout).unwrap();
    std::fs::write(
        codescout.join("workspace.toml"),
        r#"
[workspace]
name = "test"

[[project]]
id = "test"
root = "."
languages = ["kotlin"]

[[project]]
id = "svc"
root = "svc"
languages = ["typescript"]
"#,
    )
    .unwrap();
    std::fs::write(
        codescout.join("project.toml"),
        "[project]\nname = \"test\"\nlanguages = [\"kotlin\"]\n",
    )
    .unwrap();

    // Only the project-local layout is populated — the live shape that produced
    // "None yet": `p.memory` is workspace-resolved on the focus-switch path, and
    // the workspace tree is empty.
    let project_local = svc.join(".codescout").join("memories");
    std::fs::create_dir_all(&project_local).unwrap();
    std::fs::write(project_local.join("architecture.md"), "# Arch").unwrap();
    std::fs::write(project_local.join("gotchas.md"), "# Got").unwrap();

    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let activated = ActivateProject
        .call(json!({ "path": "svc" }), &ctx)
        .await
        .unwrap();
    let status = ctx.agent.project_status().await.expect("project status");

    assert_eq!(
        status.memories,
        vec!["architecture".to_string(), "gotchas".to_string()],
        "the status block must see the project-local layout too: {:?}",
        status.memories
    );
    assert_eq!(
        activated["memories"],
        json!(status.memories),
        "the status block and the activation JSON ride in the SAME message — a \
         caller reading one and then the other cannot tell which is lying: \
         activate={:?} status={:?}",
        activated["memories"],
        status.memories
    );
}

// --- index envelope: `workspace(status)` must not claim currency it never checked ---
// docs/issues/archive/2026-08-31-workspace-status-claims-up-to-date-without-checking-git-sync.md
//
// WHAT THESE COVER, AND WHAT THEY DO NOT. The fix has two sites and these reach
// only one. They mutate `index_envelope` — the three-state mapping, which is
// where the defect lived. They cannot reach the CALL SITE in `ProjectStatus/call`
// that passes `git_sync_status(&root)` in: re-hardcoding that arm back to
// `json!({"status": "up_to_date", ...})` leaves every test below green, because
// none of them goes through `ProjectStatus.call`.
//
// That arm is guarded by nothing here and is not cheaply guardable: it is behind
// `RetrievalClient::from_env`, needs a populated Qdrant to reach `chunks > 0`,
// and the client is not injectable at that point. The observer that would catch
// a regression is a live `workspace(action="status")` against a rebuilt binary,
// which is how this fix was verified rather than by these tests alone. Say so
// here, or five green ticks read as end-to-end protection they do not provide.

/// A populated index that is BEHIND HEAD must report `behind`, not `up_to_date`.
///
/// The gap in this fixture is deliberately **one** commit, and that `1` is
/// load-bearing. The defect is independent of the gap — `chunks > 0` is
/// satisfied at any magnitude — so a comfortable fixture (50 commits, 20 files)
/// passes under the correct fix *and* under a wrong one that merely thresholds
/// on staleness, and cannot tell them apart. One commit is the only gap a
/// threshold-shaped fix fails. A tidy-up that rounds this up to "a clearly
/// stale index" leaves the test green and no longer discriminating.
#[test]
fn a_populated_index_one_commit_behind_head_reports_behind() {
    let env = index_envelope(
        53_894,
        1_754,
        Some(json!({
            "status": "behind",
            "behind_commits": 1,
            "last_indexed_commit": "aa7d5039",
            "head_commit": "43c2f81a",
        })),
    );

    assert_eq!(
        env["status"], "behind",
        "an index one commit behind HEAD is not up to date; `chunks > 0` is not \
         a statement about currency: {env}"
    );
    assert_eq!(
        env["behind_commits"], 1,
        "the caller needs the distance, not just the verdict: {env}"
    );
    assert_eq!(env["last_indexed_commit"], "aa7d5039", "{env}");
    assert_eq!(env["head_commit"], "43c2f81a", "{env}");
    assert_eq!(env["files"], 1_754, "counts survive the behind arm: {env}");
    assert_eq!(
        env["chunks"], 53_894,
        "counts survive the behind arm: {env}"
    );
}

/// Non-vacuity guard for the test above: `up_to_date` must still be reachable.
///
/// Without this, `a_populated_index_one_commit_behind_head_reports_behind` is
/// equally satisfied by a mutation that hardcodes `"behind"` — swapping one
/// unconditional answer for another. This pins the other direction, so the pair
/// is only satisfied by actually reading `git_sync`.
#[test]
fn a_populated_index_level_with_head_still_reports_up_to_date() {
    let env = index_envelope(
        53_993,
        1_757,
        Some(json!({
            "status": "up_to_date",
            "behind_commits": 0,
            "last_indexed_commit": "83b5651d",
            "head_commit": "83b5651d",
        })),
    );

    assert_eq!(
        env["status"], "up_to_date",
        "level with HEAD is exactly when this word is earned: {env}"
    );
    assert_eq!(env["behind_commits"], 0, "{env}");
}

/// When freshness is INDETERMINATE the envelope must weaken its claim, not
/// default to the strong one.
///
/// `git_sync_status` returns `None` for a non-git root, a missing sidecar, or an
/// unreadable HEAD — cases where currency is unknowable rather than known-good.
/// `indexed` is the honest word, and it is the one `build_activation_response`
/// already uses for "a usable index exists".
#[test]
fn an_index_whose_freshness_cannot_be_determined_is_indexed_not_up_to_date() {
    let env = index_envelope(53_894, 1_754, None);

    assert_eq!(
        env["status"], "indexed",
        "no git_sync means currency is unknown, and `indexed` is the weaker \
         true claim: {env}"
    );
    assert_eq!(
        env["files"], 1_754,
        "a usable index still reports its counts: {env}"
    );
    assert!(
        env.get("behind_commits").is_none(),
        "a distance we could not measure must not be invented: {env}"
    );
}

/// A behind index must be pointed at the call that FIXES it.
///
/// The shipped hint names `index(action='status')`, which only re-reports the
/// staleness. The remedy is `build`, and a reader acts on the remedy.
#[test]
fn a_behind_index_is_pointed_at_build_rather_than_at_status() {
    let env = index_envelope(
        1,
        1,
        Some(json!({
            "status": "behind",
            "behind_commits": 1,
            "last_indexed_commit": "aaaaaaaa",
            "head_commit": "bbbbbbbb",
        })),
    );

    let hint = env["hint"].as_str().unwrap_or_default();
    assert!(
        hint.contains("index(action='build')"),
        "a stale index's hint must name the call that catches it up: {hint:?}"
    );
}

/// Every populated state renders its counts in the compact line.
///
/// `format_project_status` matched only `"up_to_date" | "behind"`, so a third
/// populated word falls to the `_` arm and prints `index:none` — reporting an
/// index that exists as absent, which is the same class of lie one layer down.
#[test]
fn the_compact_line_shows_counts_for_every_populated_index_state() {
    for status in ["up_to_date", "behind", "indexed"] {
        let out = format_project_status(&json!({
            "project_root": "/home/marius/work/claude/codescout",
            "index": { "status": status, "files": 10, "chunks": 100 },
        }));
        assert!(
            out.contains("10f/100c"),
            "`{status}` is a populated index and must show its counts, not \
             `index:none`: {out}"
        );
        assert!(
            out.contains(status),
            "the compact line must name the state it is reporting: {out}"
        );
    }
}

// ---- the repo-name note on activation ----

/// A `ToolContext` over a fresh agent, as the activation tests above build one.
async fn note_ctx() -> ToolContext {
    ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    }
}

/// A project root named `my-repo` (so the suggested name is known) with a `.codescout` folder,
/// under a temp dir that outlives the call. The root carries its own `.git`, which pins the repo
/// root there: `repo_root_of` walks up to the nearest `.git`, so without it the result would
/// depend on whether the temp dir sits inside some other checkout.
fn repo_named_my_repo() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join("my-repo");
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    (dir, root)
}

/// Activate `root` read-write or read-only and return the response JSON.
async fn activate_json(root: &std::path::Path, read_only: bool) -> Value {
    ActivateProject
        .call(
            json!({ "path": root.to_str().unwrap(), "read_only": read_only }),
            &note_ctx().await,
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn activation_notes_an_unconfirmed_repo_name() {
    let (_dir, root) = repo_named_my_repo();
    let result = activate_json(&root, false).await;
    let note = &result["repo_name_unconfirmed"];
    assert!(note.is_object(), "no repo_name_unconfirmed; got: {result}");
    assert_eq!(note["suggested"], "my-repo", "{result}");
    assert_eq!(
        note["action"], "onboarding(repo_name=\"my-repo\")",
        "a read-write activation offers the call as it is: {result}"
    );
    assert!(
        result.get("repo_name_error").is_none(),
        "an absent file is not an error: {result}"
    );
    assert!(
        !root.join(".codescout/repo.toml").exists(),
        "activation must not write a name"
    );
    let instruction = note["instruction"]
        .as_str()
        .unwrap_or_else(|| panic!("the note must carry an instruction; got: {result}"));
    assert!(instruction.contains("Ask the user"), "{instruction}");
    assert!(instruction.contains("`my-repo`"), "{instruction}");
    assert!(
        instruction.contains(".codescout/repo.toml"),
        "the instruction names the file the call writes: {instruction}"
    );
}

#[tokio::test]
async fn activation_omits_the_note_when_a_name_exists() {
    let (_dir, root) = repo_named_my_repo();
    crate::librarian::identity::repo_name::write(
        &root,
        &crate::librarian::identity::repo_name::RepoName::parse("codescout").unwrap(),
    )
    .unwrap();
    let result = activate_json(&root, false).await;
    assert!(
        result.get("repo_name_unconfirmed").is_none(),
        "a confirmed name needs no note; got: {result}"
    );
    assert!(result.get("repo_name_error").is_none(), "{result}");
}

#[tokio::test]
async fn activation_omits_the_note_after_a_decline() {
    // Control: the same shape of project without the marker is noted.
    let (_dir_a, undeclined) = repo_named_my_repo();
    let control = activate_json(&undeclined, false).await;
    assert!(
        control["repo_name_unconfirmed"].is_object(),
        "control must be noted: {control}"
    );

    let (_dir_b, declined) = repo_named_my_repo();
    std::fs::write(
        declined.join(".codescout/project.toml"),
        "[project]\nname = \"t\"\nrepo_name_declined = true\n",
    )
    .unwrap();
    let result = activate_json(&declined, false).await;
    assert!(
        result.get("repo_name_unconfirmed").is_none(),
        "a declined dialog is not nagged about again; got: {result}"
    );
    assert!(result.get("repo_name_error").is_none(), "{result}");
}

#[tokio::test]
#[ignore = "read-only activation is off until the 2026-12-12 review: re-enable when AgentInner::resolve_read_only is restored"]
async fn a_read_only_activation_carries_no_repo_name_note() {
    // `Onboarding::is_write` is always true, so a read-only activation refuses the call: the
    // activation carries no note that leads to it.
    assert!(crate::tools::Tool::is_write(
        &crate::tools::onboarding::Onboarding,
        &json!({"repo_name": "my-repo"})
    ));
    // Control: the same project, read-write, is noted.
    let (_dir_rw, rw_root) = repo_named_my_repo();
    let rw = activate_json(&rw_root, false).await;
    assert!(rw["repo_name_unconfirmed"].is_object(), "control: {rw}");

    let (_dir, root) = repo_named_my_repo();
    let result = activate_json(&root, true).await;
    assert_eq!(result["read_only"], true, "{result}");
    assert!(
        result.get("repo_name_unconfirmed").is_none(),
        "a read-only activation browses the repo and is not asked to name it: {result}"
    );
    assert!(result.get("repo_name_error").is_none(), "{result}");
    let compact = format_activate_project(&result);
    assert!(!compact.contains("REPO NAME"), "{compact}");
    assert!(!compact.contains("onboarding(repo_name"), "{compact}");
    assert!(
        !root.join(".codescout/repo.toml").exists(),
        "activation must not write a name"
    );

    // An unreadable name file is still reported when the activation is read-only.
    let (_dir_bad, bad) = repo_named_my_repo();
    std::fs::write(bad.join(".codescout/repo.toml"), "name = \n[[[").unwrap();
    let result = activate_json(&bad, true).await;
    assert!(result.get("repo_name_unconfirmed").is_none(), "{result}");
    let error = result["repo_name_error"]
        .as_str()
        .unwrap_or_else(|| panic!("no repo_name_error in a read-only activation: {result}"));
    assert!(error.contains("repo.toml"), "{error}");
    let compact = format_activate_project(&result);
    assert!(compact.contains("REPO NAME UNREADABLE"), "{compact}");
}

#[tokio::test]
#[ignore = "read-only activation is off until the 2026-12-12 review: re-enable when AgentInner::resolve_read_only is restored"]
async fn the_compact_form_carries_the_note() {
    let (_dir, root) = repo_named_my_repo();
    let result = activate_json(&root, false).await;
    let compact = format_activate_project(&result);
    let banner: Vec<&str> = compact
        .lines()
        .filter(|l| l.contains("onboarding(repo_name=\"my-repo\")"))
        .collect();
    assert_eq!(banner.len(), 1, "exactly one banner line: {compact}");
    // The banner is the only place a caller on the overflow path reads the remedy, so it must say
    // that the call writes a committed file, as the JSON `instruction` does.
    assert!(
        banner[0].contains(".codescout/repo.toml"),
        "the banner does not say the call writes a committed file: {}",
        banner[0]
    );
    assert!(
        compact.contains("activated · my-repo (rw)"),
        "the summary line stays: {compact}"
    );

    // Read-only: no banner, the activation does not ask to name a repo it only browses.
    let ro = format_activate_project(&activate_json(&root, true).await);
    assert!(!ro.contains("REPO NAME"), "{ro}");
    assert!(!ro.contains("onboarding(repo_name"), "{ro}");

    // Without the block there is no banner.
    let plain = format_activate_project(&json!({
        "project": "p", "read_only": false, "memories": [], "index": {"status": "indexed"}
    }));
    assert!(!plain.contains("repo_name"), "{plain}");
    assert!(!plain.contains("REPO NAME"), "{plain}");
}

#[tokio::test]
async fn a_malformed_repo_toml_is_reported_not_treated_as_unconfirmed() {
    for (label, text) in [
        ("not toml", "name = \n[[["),
        ("non-canonical name", "name = \"Not A Name\"\n"),
    ] {
        let (_dir, root) = repo_named_my_repo();
        std::fs::write(root.join(".codescout/repo.toml"), text).unwrap();
        let result = activate_json(&root, false).await;
        assert!(
            result.get("repo_name_unconfirmed").is_none(),
            "{label}: an unreadable name must not read as unconfirmed, nor suggest a write: {result}"
        );
        let error = result["repo_name_error"]
            .as_str()
            .unwrap_or_else(|| panic!("{label}: no repo_name_error; got: {result}"));
        assert!(error.contains("repo.toml"), "{label}: {error}");
        assert!(!error.contains('\n'), "{label}: one line: {error:?}");
        assert!(
            !error.contains("onboarding(repo_name"),
            "{label}: no write is offered: {error}"
        );
        // The compact form reports it too, once, and offers no write.
        let compact = format_activate_project(&result);
        assert_eq!(
            compact.lines().filter(|l| l.contains("repo.toml")).count(),
            1,
            "{label}: {compact}"
        );
        assert!(
            !compact.contains("onboarding(repo_name"),
            "{label}: {compact}"
        );
        assert_eq!(
            std::fs::read_to_string(root.join(".codescout/repo.toml")).unwrap(),
            text,
            "{label}: activation must not touch the file"
        );
    }
}
