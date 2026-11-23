//! The G6 sweep (E4c-2 Task 7): on the derived path no output of the actions E4c2-R1 lists names
//! a document by a 16-hex id or by an absolute path, except at the allowlisted places, each owned
//! by the plan that removes it (R1 "Out"); and every object of those outputs that names a document
//! stays addressable, by `key` or by `id`.
//!
//! One opted-in fixture of uniquely keyed documents, each with an old-catalog row (the write
//! actions resolve a key over the old catalog, E4c2-R6), runs every in-scope action by key:
//! `get`, structured `find` (its items and the claim hint), `graph` (citations, an event node and
//! a `mutates` edge), `state_at` (a `**Supersedes:**` relation), `workspace_state_at` (through
//! the `librarian` tool), `event_create` and `event_list` (an event with `also_mutates`), and the
//! writes `create`, `update`, `augment`, `append_entry`, `update_entry` and `link` (a
//! `supersedes` link), and last the derived `link_scan` report over a document that quotes a
//! 16-hex id in prose. `get` also runs by the hex id, so its `id_note` echo is reached, and on
//! the created document, whose frontmatter holds its hex id.
//!
//! Not swept, because the whole action is outside E4c2-R1 (each one shows a 16-hex id on the
//! derived path until its plan): semantic `find` and `librarian(context)` (E5); `delete`,
//! `gather`, `refresh` and `list_stale` (E6); `move`, `graft` and `rekey_prefix` (E7);
//! `audit_log` (E8). `doctor` is swept for one row of a file-grain check (checks 25-44 of the E4d
//! scout's table, which name their document by `key` and `rel_path` since E4d Task 3b): the rest
//! of its report is not swept, because its catalog checks (1-24) keep `artifact_id` and absolute
//! paths until E6-E8 (E4d-R9) and `catalog_health` holds maps keyed by absolute roots (E8).
//!
//! What the sweep does not see, within the actions it runs:
//!
//! - What the MCP dispatch adds: the sweep calls `Artifact::call` and `Librarian::call`, so
//!   nothing `Tool::call_content` (`src/tools/core/types.rs`) does runs, such as the `wrote_to`
//!   checkout path that `annotate_write_root` puts on a write in a repository with linked
//!   worktrees, or the guide-hint blocks (`src/tools/core/guide_emit.rs`).
//! - Refusals: every call here succeeds, so no refusal message is read.
//! - The `withheld` text that `read_door::withhold_row_fields` puts on a `find` item whose file
//!   the read door refuses.
//! - E4c2-R3 cases (c) and (d): every document is uniquely keyed and in the session's
//!   repository, and every check runs, so no output keeps `id` for another repository or for a
//!   check that could not run. Umbrella scope is not reached either: `find` runs at its default
//!   scope.
//! - The CLI human renderers (`src/cli/format.rs`), which print these outputs in another shape.

use std::path::{Path, PathBuf};

use regex::Regex;
use serde_json::{json, Value};

use super::librarian::Librarian;
use super::{artifact::Artifact, Tool, ToolContext};
use crate::librarian::catalog::artifact::{ArtifactRow, TestArtifactRowBuilder};
use crate::librarian::catalog::augmentation::{self, AugmentationRow};
use crate::librarian::catalog::links::{self, LinkRow};
use crate::librarian::catalog::observations::{self, ObservationRow};
use crate::librarian::derived::testkit::{git, opted_in};
use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};

/// A place a derived output may still carry a 16-hex id or an absolute path: an exact JSON pointer
/// into the sweep's outputs (`*` stands for one array index, nothing wider), and the plan that
/// removes it (E4c2-R1 "Out"), or [`UNOWNED`].
struct Allowed {
    pointer: &'static str,
    owner: &'static str,
}

/// Every allowed place. Each is also asserted present in the fixture's output, so an entry whose
/// field has gone fails ([`no_derived_path_output_names_a_document_by_hex_or_absolute_path`]).
const ALLOWLIST: &[Allowed] = &[
    Allowed {
        pointer: "/get_by_hex/id_note",
        owner: "E6 (`get`'s `id_note` echo)",
    },
    // The scope a result names (ADR 2026-08-27, negative results name their scope): the session's
    // project folder and git root, a checkout and not a document. E4c2-R1 does not list it.
    Allowed {
        pointer: "/find/scope/abs_path",
        owner: UNOWNED,
    },
    Allowed {
        pointer: "/find/scope/git_root",
        owner: UNOWNED,
    },
    Allowed {
        pointer: "/find_bugs/scope/abs_path",
        owner: UNOWNED,
    },
    Allowed {
        pointer: "/find_bugs/scope/git_root",
        owner: UNOWNED,
    },
    Allowed {
        pointer: "/workspace_state_at/scope/abs_path",
        owner: UNOWNED,
    },
    Allowed {
        pointer: "/workspace_state_at/scope/git_root",
        owner: UNOWNED,
    },
    // The derived `link_scan` lint quotes each legacy form as the file writes it (spec § grammar:
    // "`link_scan` reports them as lint with the grammar form to use"), so the `raw` of a
    // `hex_id` item is that 16-hex id by design: it is the text to replace, not a name the output
    // gives a document (the item names its document by `key` and `rel_path`, the target by
    // `cite_as`). It stays while files quote hex ids, so no plan removes the field.
    Allowed {
        pointer: "/link_scan/legacy_forms/items/*/raw",
        owner: UNOWNED,
    },
];

/// The owner of an allowed place no plan names (the `scope` block names the checkout).
const UNOWNED: &str = "no plan names it; owner unknown";

/// The fields E4c-2 itself converts (E4c2-R1 "In"), as pointers of the sweep's outputs: no
/// allowlist entry may name one ([`the_sweep_allowlist_names_no_field_this_plan_owns`]).
const OWNED: &[&str] = &[
    "/get/id",
    "/get/abs_path",
    "/get_by_hex/id",
    "/get_by_hex/abs_path",
    "/get_created/id",
    "/get_created/abs_path",
    "/find/items/*/id",
    "/find/items/*/abs_path",
    "/find_bugs/items/*/id",
    "/find_bugs/items/*/abs_path",
    "/find_bugs/hints/claimable/unclaimed/*",
    "/workspace_state_at/artifacts/*/id",
    "/workspace_state_at/artifacts/*/abs_path",
    "/workspace_state_at/artifacts/*/supersession_chain/*",
    "/graph/nodes/*/id",
    "/graph/nodes/*/artifact_id",
    "/graph/edges/*/src",
    "/graph/edges/*/dst",
    "/graph_events/nodes/*/artifact_id",
    "/graph_events/edges/*/src",
    "/graph_events/edges/*/dst",
    "/state_at/id",
    "/state_at/supersession_chain/*",
    "/event_list/items/*/mutates_artifacts/*",
    "/create/id",
    "/create/abs_path",
    "/update/id",
    "/update/abs_path",
    "/augment/id",
    "/augment/abs_path",
    "/append_entry/artifact_id",
    "/append_entry/abs_path",
    "/update_entry/artifact_id",
    "/update_entry/abs_path",
    "/link/id",
    "/link/abs_path",
    "/link/superseded/id",
    "/link/superseded/abs_path",
];

const ALPHA: &str = "docs/specs/alpha.md";
const BETA: &str = "docs/specs/beta.md";
const OLD_PLAN: &str = "docs/specs/old-plan.md";
const NEW_PLAN: &str = "docs/specs/new-plan.md";
const PRIOR_PLAN: &str = "docs/specs/prior-plan.md";
const TRACKER_REL: &str = "docs/trackers/ledger.md";
const BUG: &str = "docs/issues/open-bug.md";
/// The document the derived `link_scan` lints: it quotes a 16-hex id in prose.
const LEGACY_REL: &str = "docs/specs/legacy.md";

/// The items a structured `find` lists in the fixture before any write: its documents but
/// `old-plan`, whose `status: superseded` the default `find` leaves out (measured 2026-11-20).
const FIND_ITEMS: usize = 6;

fn spec_text(title: &str, status: &str, body: &str) -> String {
    format!("---\nkind: spec\ntitle: {title}\nstatus: {status}\n---\n\n# {title}\n\n{body}\n")
}

/// The old catalog's row of `rel` under `root`, at the id E3's rule gives it.
fn row(root: &Path, rel: &str, kind: &str) -> ArtifactRow {
    TestArtifactRowBuilder::new(&id_at(root, rel))
        .with_abs_path(root.join(rel))
        .with_kind(kind)
        .build()
}

/// The fixture: every document uniquely keyed and committed, the old catalog holding a row for
/// each, the tracker's augmentation (entry collection `items`), catalog-only links from and to
/// `alpha` (which the derived `get` does not show, E4d-R6) and an observation on it; `alpha`'s file
/// cites `beta` and `beta`'s cites `alpha`, so the derived `get` shows `links` both ways, from the
/// index. Returns the temp dir, the root and the derived context of a plain session.
fn fixture() -> (tempfile::TempDir, PathBuf, ToolContext) {
    let alpha = spec_text(
        "Alpha",
        "active",
        "Cites [[beta]].\n\n## Relations\n\n**Supersedes:** [[old-plan]]",
    );
    // `single_writer`, so `event_create` writes the event's text twin into it and the derived
    // `event_list` and `graph` read the event back.
    // Beta cites alpha, so the derived `get` of alpha has an incoming link from the index (E4d-R6).
    let beta = spec_text("Beta", "active", "Back to [[alpha]].").replacen(
        "status: active\n",
        "status: active\nsingle_writer: true\n",
        1,
    );
    let old_plan = spec_text("Old plan", "superseded", "content");
    let new_plan = spec_text("New plan", "active", "content");
    let prior_plan = spec_text("Prior plan", "draft", "content");
    let tracker = "---\nkind: tracker\ntitle: Ledger\nstatus: active\nentry_prefix: R\n---\n\n\
                   # Ledger\n\n## Template\n\n## R-1 — a\n\nfirst\n";
    // The fence it never closes is what makes doctor's `unterminated_fence`, a file-grain check,
    // give the sweep its one derived doctor row.
    let bug = "---\nkind: bug\ntitle: Open bug\nstatus: open\n---\n\n# Open bug\n\nbroken\n\n```\nnever closed\n";
    let files: [(&str, &str, &str); 7] = [
        (ALPHA, alpha.as_str(), "spec"),
        (BETA, beta.as_str(), "spec"),
        (OLD_PLAN, old_plan.as_str(), "spec"),
        (NEW_PLAN, new_plan.as_str(), "spec"),
        (PRIOR_PLAN, prior_plan.as_str(), "spec"),
        (TRACKER_REL, tracker, "tracker"),
        (BUG, bug, "bug"),
    ];
    let committed: Vec<(&str, &str)> = files.iter().map(|(rel, text, _)| (*rel, *text)).collect();
    let (tmp, root) = opted_in(&committed);
    let rows: Vec<ArtifactRow> = files
        .iter()
        .map(|(rel, _, kind)| row(&root, rel, kind))
        .collect();
    let ctx = derived_ctx(plain(&root), &rows);
    {
        let cat = ctx.catalog.lock();
        augmentation::upsert(
            &cat,
            &AugmentationRow {
                artifact_id: id_at(&root, TRACKER_REL),
                prompt: "p".into(),
                params: r#"{"items":[{"id":"F-1","t":"a"}],"note":"base"}"#.into(),
                last_refreshed_at: None,
                refresh_count: 0,
                created_at: "2026-01-01T00:00:00.000Z".into(),
                updated_at: "2026-01-01T00:00:00.000Z".into(),
                render_template: None,
                params_schema: None,
                append_mode: false,
                history_cap: None,
                entry_collection: Some("items".into()),
                refreshed_at_commit: None,
            },
        )
        .unwrap();
        links::insert(
            &cat,
            &LinkRow {
                src_id: id_at(&root, ALPHA),
                dst_id: id_at(&root, BETA),
                rel: "implements".into(),
                created_at: 0,
            },
        )
        .unwrap();
        links::insert(
            &cat,
            &LinkRow {
                src_id: id_at(&root, BETA),
                dst_id: id_at(&root, ALPHA),
                rel: "cites".into(),
                created_at: 0,
            },
        )
        .unwrap();
        observations::insert(
            &cat,
            &ObservationRow {
                id: None,
                artifact_id: id_at(&root, ALPHA),
                text: "a note".into(),
                source: None,
                created_at: 0,
            },
        )
        .unwrap();
    }
    (tmp, root, ctx)
}

async fn doc(ctx: &ToolContext, args: Value) -> Value {
    Artifact
        .call(ctx, args.clone())
        .await
        .unwrap_or_else(|e| panic!("doc {args}: {e:#}"))
}

/// Every in-scope output of the fixture, by name: reads first, then the event, then the writes.
async fn sweep_outputs(root: &Path, ctx: &ToolContext) -> Value {
    let head = git(root, &["rev-parse", "HEAD"]).trim().to_owned();
    let mut out = serde_json::Map::new();
    let mut put = |name: &str, v: Value| {
        out.insert(name.to_owned(), v);
    };

    let get = |id: String| {
        json!({"action": "get", "id": id, "include_links": true,
               "include_observations": true})
    };
    put("get", doc(ctx, get("alpha".to_owned())).await);
    put("get_by_hex", doc(ctx, get(id_at(root, ALPHA))).await);
    put("find", doc(ctx, json!({"action": "find"})).await);
    put(
        "find_bugs",
        doc(ctx, json!({"action": "find", "kind": "bug"})).await,
    );
    put(
        "graph",
        doc(ctx, json!({"action": "graph", "id": "alpha", "depth": 1})).await,
    );
    put(
        "state_at",
        doc(
            ctx,
            json!({"action": "state_at", "id": "alpha", "commit": head}),
        )
        .await,
    );
    put(
        "workspace_state_at",
        Librarian
            .call(ctx, json!({"action": "workspace_state_at", "commit": head}))
            .await
            .unwrap_or_else(|e| panic!("workspace_state_at: {e:#}")),
    );
    // One derived doctor row, of a file-grain check (E4d Task 3b): the rest of the report is
    // outside the sweep (see the module doc).
    let doctor = Librarian
        .call(ctx, json!({"action": "doctor"}))
        .await
        .unwrap_or_else(|e| panic!("doctor: {e:#}"));
    put(
        "doctor_row",
        doctor["violations"]
            .as_array()
            .and_then(|rows| rows.iter().find(|v| v["check"] == "unterminated_fence"))
            .cloned()
            .unwrap_or_else(|| panic!("doctor reports the bug's open fence: {doctor:#}")),
    );

    put(
        "event_create",
        doc(
            ctx,
            json!({"action": "event_create", "id": "beta",
                   "event": {"kind": "note", "payload": {"text": "sweep"},
                             "also_mutates": ["alpha"]}}),
        )
        .await,
    );
    put(
        "event_list",
        doc(ctx, json!({"action": "event_list", "id": "beta"})).await,
    );
    put(
        "graph_events",
        doc(
            ctx,
            json!({"action": "graph", "id": "beta", "depth": 1, "include_events": true}),
        )
        .await,
    );

    put(
        "create",
        doc(
            ctx,
            json!({"action": "create", "rel_path": "docs/specs/gamma.md", "kind": "spec",
                   "title": "Gamma", "body": "body"}),
        )
        .await,
    );
    // A derived create writes no `id:` (E6b O-1), and a file the old arm wrote holds its hex id:
    // seeded here, so `get_created` reads a file whose frontmatter holds the id it must not echo.
    let gamma = root.join("docs/specs/gamma.md");
    let text = std::fs::read_to_string(&gamma).unwrap();
    let declared = format!("---\nid: {}\n", id_at(root, "docs/specs/gamma.md"));
    std::fs::write(&gamma, text.replacen("---\n", &declared, 1)).unwrap();
    put(
        "get_created",
        doc(ctx, json!({"action": "get", "id": "gamma"})).await,
    );
    put(
        "update",
        doc(
            ctx,
            json!({"action": "update", "id": "gamma", "patch": {"title": "Gamma two"}}),
        )
        .await,
    );
    put(
        "augment",
        doc(
            ctx,
            json!({"action": "augment", "id": "ledger", "merge": true,
                   "augment": {"params": {"note": "x"}}}),
        )
        .await,
    );
    put(
        "append_entry",
        doc(
            ctx,
            json!({"action": "append_entry", "id": "ledger", "id_prefix": "R",
                   "anchor_heading": "## Template", "title": "second", "body": "b"}),
        )
        .await,
    );
    put(
        "update_entry",
        doc(
            ctx,
            json!({"action": "update_entry", "id": "ledger", "entry_collection": "items",
                   "entry_id": "F-1", "fields": {"t": "b"}}),
        )
        .await,
    );
    put(
        "link",
        doc(
            ctx,
            json!({"action": "link", "src_id": "new-plan", "dst_id": "prior-plan",
                   "rel": "supersedes"}),
        )
        .await,
    );
    // The derived `link_scan` report (final review t4m5), last: the document it lints, which
    // quotes `beta`'s 16-hex id in prose, is written here so that no output above reads it.
    std::fs::write(
        root.join(LEGACY_REL),
        format!("# Legacy\n\nSee {}.\n", id_at(root, BETA)),
    )
    .unwrap();
    put(
        "link_scan",
        Librarian
            .call(ctx, json!({"action": "link_scan"}))
            .await
            .unwrap_or_else(|e| panic!("link_scan: {e:#}")),
    );
    Value::Object(out)
}

/// One JSON pointer segment, escaped (RFC 6901).
fn segment(text: &str) -> String {
    text.replace('~', "~0").replace('/', "~1")
}

/// Every string of `v` (values, and object keys as `<pointer>/<key>#key`), with its pointer.
fn strings(v: &Value, pointer: &str, acc: &mut Vec<(String, String)>) {
    match v {
        Value::String(s) => acc.push((pointer.to_owned(), s.clone())),
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                strings(item, &format!("{pointer}/{i}"), acc);
            }
        }
        Value::Object(map) => {
            for (k, item) in map {
                let at = format!("{pointer}/{}", segment(k));
                acc.push((format!("{at}#key"), k.clone()));
                strings(item, &at, acc);
            }
        }
        _ => {}
    }
}

/// Whether the concrete `pointer` matches the allowlist `pattern`, where a `*` segment matches
/// one array index only.
fn matches(pattern: &str, pointer: &str) -> bool {
    let (p, c): (Vec<&str>, Vec<&str>) =
        (pattern.split('/').collect(), pointer.split('/').collect());
    p.len() == c.len()
        && p.iter().zip(&c).all(|(want, got)| {
            *want == *got
                || (*want == "*" && !got.is_empty() && got.bytes().all(|b| b.is_ascii_digit()))
        })
}

/// The pointers of `outputs` that name a document by a 16-hex id or by a path under `root`.
fn findings(outputs: &Value, root: &Path) -> Vec<(String, String)> {
    let hex = Regex::new(r"\b[0-9a-f]{16}\b").unwrap();
    let root = root.to_string_lossy().into_owned();
    let mut all = Vec::new();
    strings(outputs, "", &mut all);
    all.into_iter()
        .filter(|(_, s)| hex.is_match(s) || s.contains(&root))
        .collect()
}

/// Every object of `v` that names a document (it has a `rel_path`, or it is a `graph` artifact
/// node, `{node_type: "artifact"}`, which has none), and the `state_at` top level, that carries
/// neither a non-empty `key` nor a non-empty `id`.
fn unaddressable(v: &Value, pointer: &str, acc: &mut Vec<String>) {
    let named = |obj: &serde_json::Map<String, Value>, field: &str| {
        obj.get(field)
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty())
    };
    match v {
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                unaddressable(item, &format!("{pointer}/{i}"), acc);
            }
        }
        Value::Object(map) => {
            let names_a_document = map.contains_key("rel_path")
                || map.get("node_type").and_then(Value::as_str) == Some("artifact")
                || pointer == "/state_at";
            if names_a_document && !named(map, "key") && !named(map, "id") {
                acc.push(pointer.to_owned());
            }
            for (k, item) in map {
                unaddressable(item, &format!("{pointer}/{}", segment(k)), acc);
            }
        }
        _ => {}
    }
}

// mutation (run 2026-11-20): skip `DocNames::put` in get_derived.rs, in workspace_state_at.rs, or
// in create.rs: the sweep reports `/get/id` and `/get/abs_path`, `/workspace_state_at/artifacts/N/id`,
// or `/create/id`. Drop `key` from a derived `graph` artifact node (graph.rs `derived_graph`): the
// walk reports `/graph/nodes/N`; give it a wrong key: the graph-key assertion reds (fix wave F5).
// Name doctor's derived rows the old way (`ScanDoc::violation` always `Violation::new`, run
// 2026-11-21): the sweep reports `/doctor_row/artifact_id`. Read `get`'s outgoing edges only
// (`get_derived::links_of` drops `edges_to`, run 2026-11-21): `/get/links/incoming/0/key` reds.
#[tokio::test]
async fn no_derived_path_output_names_a_document_by_hex_or_absolute_path() {
    let (_tmp, root, ctx) = fixture();
    let outputs = sweep_outputs(&root, &ctx).await;
    let gamma = std::fs::read_to_string(root.join("docs/specs/gamma.md")).unwrap();
    assert!(
        gamma.contains(&id_at(&root, "docs/specs/gamma.md")),
        "precondition: the created file's frontmatter holds its hex id, which `get_created` must \
         not echo: {gamma}"
    );

    let hits = findings(&outputs, &root);
    let unexpected: Vec<&(String, String)> = hits
        .iter()
        .filter(|(pointer, _)| !ALLOWLIST.iter().any(|a| matches(a.pointer, pointer)))
        .collect();
    assert!(
        unexpected.is_empty(),
        "derived outputs name a document by a 16-hex id or an absolute path at places no plan \
         owns: {unexpected:#?}\n(outputs: {outputs:#})"
    );

    // A stale entry fails: each allowed place is in the fixture's output and holds what it is
    // allowed for.
    for allowed in ALLOWLIST {
        assert!(
            hits.iter()
                .any(|(pointer, _)| matches(allowed.pointer, pointer)),
            "the allowlist entry {} (owner {}) matches no 16-hex id or path of the output: \
             remove it\n(outputs: {outputs:#})",
            allowed.pointer,
            allowed.owner
        );
    }

    let mut gaps = Vec::new();
    unaddressable(&outputs, "", &mut gaps);
    assert!(
        gaps.is_empty(),
        "objects that name a document carry neither `key` nor `id`: {gaps:?}\n(outputs: \
         {outputs:#})"
    );

    // The walks above have something to walk: `find` lists the fixture's documents, `find` of
    // bugs its one bug, and the `graph` of `alpha` has artifact nodes named by key and an edge.
    let items = |name: &str| -> Vec<Value> {
        outputs[name]["items"]
            .as_array()
            .unwrap_or_else(|| panic!("{name} items: {outputs:#}"))
            .clone()
    };
    let keys_of =
        |list: &[Value]| -> Vec<Value> { list.iter().map(|i| i["key"].clone()).collect() };
    assert_eq!(items("find").len(), FIND_ITEMS, "{outputs:#}");
    assert!(
        keys_of(&items("find")).contains(&json!("alpha")),
        "a find item names `alpha` by key: {outputs:#}"
    );
    assert_eq!(
        keys_of(&items("find_bugs")),
        [json!("open-bug")],
        "{outputs:#}"
    );
    let graph_nodes = outputs["graph"]["nodes"]
        .as_array()
        .unwrap_or_else(|| panic!("graph nodes: {outputs:#}"));
    let artifact_keys: Vec<&Value> = graph_nodes
        .iter()
        .filter(|n| n["node_type"] == "artifact")
        .map(|n| &n["key"])
        .collect();
    assert!(
        artifact_keys.contains(&&json!("alpha")) && artifact_keys.contains(&&json!("beta")),
        "the graph of `alpha` names its artifact nodes by key: {outputs:#}"
    );
    assert!(
        outputs["graph"]["edges"]
            .as_array()
            .is_some_and(|edges| !edges.is_empty()),
        "the graph of `alpha` has an edge: {outputs:#}"
    );

    // The sweep is not vacuous: each output that names a document by key does so.
    for (pointer, want) in [
        ("/get/key", "alpha"),
        ("/find_bugs/hints/claimable/unclaimed/0", "open-bug"),
        ("/state_at/key", "alpha"),
        ("/state_at/supersession_chain/0", "old-plan"),
        ("/create/key", "gamma"),
        ("/get_created/key", "gamma"),
        ("/update/key", "gamma"),
        ("/augment/key", "ledger"),
        ("/append_entry/key", "ledger"),
        ("/update_entry/key", "ledger"),
        ("/link/superseded/key", "prior-plan"),
        ("/doctor_row/key", "open-bug"),
        ("/doctor_row/path", BUG),
        // E4d-R6: the derived links name each end by key; the catalog-only `implements` link of
        // the fixture is not among them.
        ("/get/links/outgoing/0/key", "beta"),
        ("/get/links/outgoing/1/key", "old-plan"),
        ("/get/links/outgoing/1/rel", "supersedes"),
        ("/get/links/incoming/0/key", "beta"),
        ("/get_by_hex/links/outgoing/0/key", "beta"),
        ("/get_by_hex/links/incoming/0/key", "beta"),
        // Final review t4m5: the derived `link_scan` names the linting document by key and the
        // quoted id's document by its grammar form.
        ("/link_scan/legacy_forms/items/0/key", "legacy"),
        ("/link_scan/legacy_forms/items/0/form", "hex_id"),
        ("/link_scan/legacy_forms/items/0/cite_as", "[[beta]]"),
    ] {
        assert_eq!(
            outputs.pointer(pointer),
            Some(&json!(want)),
            "{pointer}\n(outputs: {outputs:#})"
        );
    }
    for name in ["get", "get_by_hex"] {
        assert_eq!(
            outputs[name]["links"]["outgoing"].as_array().map(Vec::len),
            Some(2),
            "{name}: the derived links are the two citations of alpha's file, not the catalog's \
             `implements` link\n(outputs: {outputs:#})"
        );
    }
    let mutates: Vec<&Value> = outputs["event_list"]["items"]
        .as_array()
        .unwrap_or_else(|| panic!("event_list items: {outputs:#}"))
        .iter()
        .filter_map(|e| e["mutates_artifacts"].as_array())
        .flatten()
        .collect();
    assert!(
        mutates.contains(&&json!("alpha")),
        "the event names what it mutates by key: {outputs:#}"
    );
    let graph = &outputs["graph_events"];
    let event_id = &outputs["event_create"]["event_id"];
    let event_node = graph["nodes"]
        .as_array()
        .unwrap_or_else(|| panic!("graph nodes: {outputs:#}"))
        .iter()
        .find(|n| n["node_type"] == "event")
        .unwrap_or_else(|| panic!("an event node: {outputs:#}"));
    assert_eq!(event_node["artifact_id"], "beta", "{outputs:#}");
    assert!(
        graph["edges"]
            .as_array()
            .unwrap()
            .contains(&json!({"src": event_id, "dst": "alpha", "rel": "mutates"})),
        "the mutates edge names its document by key: {outputs:#}"
    );
}

#[test]
fn the_sweep_allowlist_names_no_field_this_plan_owns() {
    for allowed in ALLOWLIST {
        assert!(
            !OWNED
                .iter()
                .any(|owned| *owned == allowed.pointer || matches(owned, allowed.pointer)),
            "{} is a field E4c-2 converts (E4c2-R1 In): fix the output, do not allow it",
            allowed.pointer
        );
        assert!(
            allowed.owner == UNOWNED
                || ["E5", "E6", "E7", "E8"]
                    .iter()
                    .any(|plan| allowed.owner.starts_with(plan)),
            "{} names no later plan as its owner: {}",
            allowed.pointer,
            allowed.owner
        );
        assert!(
            !allowed.pointer.contains("**")
                && allowed
                    .pointer
                    .split('/')
                    .all(|s| s == "*" || !s.contains('*')),
            "{}: a wildcard stands for one array index only",
            allowed.pointer
        );
    }
}

#[test]
fn the_sweep_matcher_takes_a_star_for_one_array_index_only() {
    assert!(matches("/get/links/*/src_id", "/get/links/0/src_id"));
    assert!(matches("/get/links/*/src_id", "/get/links/12/src_id"));
    assert!(!matches("/get/links/*/src_id", "/get/links/x/src_id"));
    assert!(!matches("/get/links/*/src_id", "/get/links/0/1/src_id"));
    assert!(!matches("/get/id_note", "/get_by_hex/id_note"));
    let hits = findings(
        &json!({"a": "0123456789abcdef", "b": "x 0123456789abcdef0 y", "c": "/r/x/f.md",
                "d": {"0123456789abcdef": 1}}),
        Path::new("/r/x"),
    );
    let pointers: Vec<&str> = hits.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(pointers, ["/a", "/c", "/d/0123456789abcdef#key"]);
}
