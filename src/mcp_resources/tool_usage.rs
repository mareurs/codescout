//! `doctor://tool-usage` — MCP resource reporting per-tool call counts,
//! error/overflow rates, and prune candidates (tools with low or zero usage).
//!
//! Powers the post-bundle-(a) idea from `docs/trackers/archive/mcp-integration-ideas-2026-04.md`
//! (#7): quantify what the token-diet actually bought us and surface rarely-used
//! tools for the next prompt-surface review.
//!
//! Returns JSON with fields: `window`, `scope` (what the recorder can and cannot
//! see: codescout MCP calls only), `total_calls` (MCP calls only), `tools[]`,
//! `door_calls` and `door[]` (the `codescout call` door's rows, counted apart),
//! `prune_candidates[]` (tools recorded with fewer than LOW_CALL_THRESHOLD calls, by stored name),
//! `unused_tools[]` (registered tools with zero calls in the window).

use super::{ResourceBytes, ResourceDescriptor, ResourceError, ResourceProvider};
use async_trait::async_trait;
use serde::Serialize;

pub const URI: &str = "doctor://tool-usage";

/// Tools called < this many times in the window are flagged as prune
/// candidates for the next prompt-surface review.
// cap-class: NOT_A_CAP — inclusion predicate for the prune-candidate label; every tool still appears in tools[] and the threshold is published in the report
const LOW_CALL_THRESHOLD: i64 = 5;

/// Default analysis window when the resource is read.
const DEFAULT_WINDOW: &str = "30d";

/// Source of truth for tool-usage data. Trait-based so tests can supply
/// deterministic stats without touching the real `usage.db`.
#[async_trait]
pub trait UsageSource: Send + Sync {
    /// Return the usage snapshot for the given window (e.g. "30d", "7d", "1h").
    ///
    /// Implementations that depend on external state (e.g. a SQLite database
    /// that may not exist yet) should return an empty snapshot rather than an
    /// error — the resource must always be readable.
    async fn snapshot(&self, window: &str) -> UsageSnapshot;

    /// Return the list of all currently-registered tool names. Used to
    /// detect tools with zero calls in the window.
    async fn registered_tools(&self) -> Vec<String>;
}

/// Usage snapshot as reported by a [`UsageSource`].
#[derive(Debug, Default, Clone)]
pub struct UsageSnapshot {
    /// MCP calls only: a `codescout call` row (`call:<tool>`) is in `door`, not here.
    pub total_calls: i64,
    pub by_tool: Vec<ToolCallStats>,
    /// `codescout call` door calls, counted apart from `total_calls`.
    pub door_calls: i64,
    pub door: Vec<ToolCallStats>,
}

/// Per-tool call statistics — maps to the shape of [`crate::usage::db::ToolStats`].
#[derive(Debug, Clone)]
pub struct ToolCallStats {
    pub tool: String,
    pub calls: i64,
    pub errors: i64,
    pub overflows: i64,
    pub error_rate_pct: f64,
    pub overflow_rate_pct: f64,
    pub p50_ms: i64,
    pub p99_ms: i64,
}

#[derive(Debug, Serialize)]
struct ReportEntry<'a> {
    name: &'a str,
    calls: i64,
    errors: i64,
    overflows: i64,
    error_rate_pct: f64,
    overflow_rate_pct: f64,
    p50_ms: i64,
    p99_ms: i64,
}
fn report_entry(t: &ToolCallStats) -> ReportEntry<'_> {
    ReportEntry {
        name: &t.tool,
        calls: t.calls,
        errors: t.errors,
        overflows: t.overflows,
        error_rate_pct: t.error_rate_pct,
        overflow_rate_pct: t.overflow_rate_pct,
        p50_ms: t.p50_ms,
        p99_ms: t.p99_ms,
    }
}

#[derive(Debug, Serialize)]
struct Report<'a> {
    window: &'a str,
    /// What the counts below cover. The recorder sees codescout MCP calls only, so
    /// a native tool's absence from `tools[]` or `unused_tools[]` means "not
    /// recorded", not "not used". See [`crate::usage::RECORDER_SCOPE`].
    scope: &'static str,
    low_call_threshold: i64,
    /// MCP calls only: the figure `scope` describes. `codescout call` door calls are in
    /// `door_calls` and `door[]`, never here.
    total_calls: i64,
    tools: Vec<ReportEntry<'a>>,
    /// `codescout call` calls recorded in the window, counted apart from `total_calls`.
    door_calls: i64,
    /// The door's rows (`call:<tool>`), one entry per row name, with the fields of `tools[]`.
    door: Vec<ReportEntry<'a>>,
    /// Tools recorded in the window with fewer than `low_call_threshold` calls (and more than
    /// none), by the name stored in the row: the registered set is not checked, so a retired tool
    /// name still appears. Door rows (`call:<tool>`) and native rows (`native:<Tool>`) are left out.
    prune_candidates: Vec<&'a str>,
    /// Registered tools not present in usage stats at all (zero calls).
    unused_tools: Vec<String>,
}

pub struct ToolUsageProvider<S: UsageSource> {
    source: S,
}

impl<S: UsageSource> ToolUsageProvider<S> {
    pub fn new(source: S) -> Self {
        Self { source }
    }
}

#[async_trait]
impl<S: UsageSource + 'static> ResourceProvider for ToolUsageProvider<S> {
    fn descriptors(&self) -> Vec<ResourceDescriptor> {
        vec![ResourceDescriptor {
            uri: URI.into(),
            name: "tool-usage".into(),
            description: Some(
                "Per-tool call counts, error/overflow rates, and prune candidates.".into(),
            ),
            mime_type: "application/json".into(),
        }]
    }

    async fn read(&self, uri: &str) -> Result<ResourceBytes, ResourceError> {
        if uri != URI {
            return Err(ResourceError::NotFound(uri.into()));
        }
        let window = DEFAULT_WINDOW;
        let snap = self.source.snapshot(window).await;
        let registered = self.source.registered_tools().await;

        // Prune candidates: tools with < LOW_CALL_THRESHOLD calls (but > 0 —
        // zero-call tools are separately flagged as `unused_tools`).
        let prune_candidates: Vec<&str> = snap
            .by_tool
            .iter()
            .filter(|t| t.calls > 0 && t.calls < LOW_CALL_THRESHOLD)
            // A `codescout call` row or a native row is a call, not a tool: nothing registers
            // `call:doc` or `native:Read`.
            .filter(|t| {
                !crate::usage::door::is_door_tool_name(&t.tool)
                    && !crate::usage::door::is_native_tool_name(&t.tool)
            })
            .map(|t| t.tool.as_str())
            .collect();

        // Unused: registered names that never appear in the usage stats.
        let seen: std::collections::HashSet<&str> =
            snap.by_tool.iter().map(|t| t.tool.as_str()).collect();
        let mut unused: Vec<String> = registered
            .into_iter()
            .filter(|n| !seen.contains(n.as_str()))
            .collect();
        unused.sort();

        let tools: Vec<ReportEntry<'_>> = snap.by_tool.iter().map(report_entry).collect();
        let door: Vec<ReportEntry<'_>> = snap.door.iter().map(report_entry).collect();

        let report = Report {
            window,
            scope: crate::usage::RECORDER_SCOPE,
            low_call_threshold: LOW_CALL_THRESHOLD,
            total_calls: snap.total_calls,
            tools,
            door_calls: snap.door_calls,
            door,
            prune_candidates,
            unused_tools: unused,
        };

        let text = serde_json::to_string_pretty(&report)
            .map_err(|e| ResourceError::Other(anyhow::Error::from(e)))?;
        Ok(ResourceBytes::Text(text))
    }
}

/// Adapter that pulls usage stats from [`crate::agent::Agent`] + the registered tools.
pub struct AgentUsageSource {
    agent: crate::agent::Agent,
    tools: Vec<std::sync::Arc<dyn crate::tools::Tool>>,
}

impl AgentUsageSource {
    pub fn new(
        agent: crate::agent::Agent,
        tools: Vec<std::sync::Arc<dyn crate::tools::Tool>>,
    ) -> Self {
        Self { agent, tools }
    }
}

#[async_trait]
impl UsageSource for AgentUsageSource {
    async fn snapshot(&self, window: &str) -> UsageSnapshot {
        let Some(root) = self.agent.project_root().await else {
            return UsageSnapshot::default();
        };
        // The usage DB may not yet exist — return empty rather than error.
        let conn = match crate::usage::db::open_db(&root) {
            Ok(c) => c,
            Err(_) => return UsageSnapshot::default(),
        };
        let stats = match crate::usage::db::query_stats(&conn, window) {
            Ok(s) => s,
            Err(_) => return UsageSnapshot::default(),
        };
        let to_call_stats = |t: crate::usage::db::ToolStats| ToolCallStats {
            tool: t.tool,
            calls: t.calls,
            errors: t.errors,
            overflows: t.overflows,
            error_rate_pct: t.error_rate_pct,
            overflow_rate_pct: t.overflow_rate_pct,
            p50_ms: t.p50_ms,
            p99_ms: t.p99_ms,
        };
        UsageSnapshot {
            total_calls: stats.total_calls,
            by_tool: stats.by_tool.into_iter().map(to_call_stats).collect(),
            door_calls: stats.door_calls,
            door: stats.door.into_iter().map(to_call_stats).collect(),
        }
    }

    async fn registered_tools(&self) -> Vec<String> {
        self.tools.iter().map(|t| t.name().to_string()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeSource {
        snap: UsageSnapshot,
        registered: Vec<String>,
    }

    #[async_trait]
    impl UsageSource for FakeSource {
        async fn snapshot(&self, _window: &str) -> UsageSnapshot {
            self.snap.clone()
        }
        async fn registered_tools(&self) -> Vec<String> {
            self.registered.clone()
        }
    }

    fn make_stats(tool: &str, calls: i64) -> ToolCallStats {
        ToolCallStats {
            tool: tool.to_string(),
            calls,
            errors: 0,
            overflows: 0,
            error_rate_pct: 0.0,
            overflow_rate_pct: 0.0,
            p50_ms: 10,
            p99_ms: 50,
        }
    }

    #[tokio::test]
    async fn descriptor_shape() {
        let provider = ToolUsageProvider::new(FakeSource {
            snap: UsageSnapshot::default(),
            registered: vec![],
        });
        let descs = provider.descriptors();
        assert_eq!(descs.len(), 1);
        assert_eq!(descs[0].uri, URI);
        assert_eq!(descs[0].mime_type, "application/json");
    }

    #[tokio::test]
    async fn unknown_uri_returns_not_found() {
        let provider = ToolUsageProvider::new(FakeSource {
            snap: UsageSnapshot::default(),
            registered: vec![],
        });
        let err = provider.read("doctor://other").await.unwrap_err();
        assert!(matches!(err, ResourceError::NotFound(_)));
    }

    #[tokio::test]
    async fn empty_snapshot_produces_empty_report() {
        let provider = ToolUsageProvider::new(FakeSource {
            snap: UsageSnapshot::default(),
            registered: vec!["symbols".into(), "tree".into()],
        });
        let bytes = provider.read(URI).await.unwrap();
        let ResourceBytes::Text(json) = bytes else {
            panic!("expected text bytes")
        };
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["total_calls"], 0);
        assert_eq!(
            parsed["door_calls"], 0,
            "the door's count is always reported"
        );
        assert_eq!(parsed["door"], serde_json::json!([]));
        assert_eq!(parsed["window"], "30d");
        // Both registered tools are unused.
        assert_eq!(
            parsed["unused_tools"],
            serde_json::json!(["symbols", "tree"])
        );
        assert_eq!(parsed["prune_candidates"], serde_json::json!([]));
    }

    #[tokio::test]
    async fn prune_candidate_flagged_when_low_usage() {
        let provider = ToolUsageProvider::new(FakeSource {
            snap: UsageSnapshot {
                total_calls: 200,
                by_tool: vec![
                    make_stats("symbols", 197), // above threshold
                    make_stats("edit_code", 2), // below threshold, but > 0 → prune candidate
                    make_stats("symbol_at", 1), // below threshold → prune candidate
                ],
                ..Default::default()
            },
            registered: vec![
                "symbols".into(),
                "edit_code".into(),
                "symbol_at".into(),
                "tree".into(), // never called → unused
            ],
        });

        let ResourceBytes::Text(json) = provider.read(URI).await.unwrap() else {
            panic!()
        };
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["total_calls"], 200);
        assert_eq!(
            parsed["prune_candidates"],
            serde_json::json!(["edit_code", "symbol_at"])
        );
        assert_eq!(parsed["unused_tools"], serde_json::json!(["tree"]));
    }

    #[tokio::test]
    async fn unused_tools_sorted_for_stable_output() {
        let provider = ToolUsageProvider::new(FakeSource {
            snap: UsageSnapshot::default(),
            // Pass in unsorted order — the report must sort for determinism.
            registered: vec!["zeta_tool".into(), "alpha_tool".into(), "beta_tool".into()],
        });
        let ResourceBytes::Text(json) = provider.read(URI).await.unwrap() else {
            panic!()
        };
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            parsed["unused_tools"],
            serde_json::json!(["alpha_tool", "beta_tool", "zeta_tool"])
        );
    }

    #[tokio::test]
    async fn tools_with_exactly_threshold_are_not_prune_candidates() {
        let provider = ToolUsageProvider::new(FakeSource {
            snap: UsageSnapshot {
                total_calls: 5,
                by_tool: vec![make_stats("some_tool", LOW_CALL_THRESHOLD)],
                ..Default::default()
            },
            registered: vec!["some_tool".into()],
        });
        let ResourceBytes::Text(json) = provider.read(URI).await.unwrap() else {
            panic!()
        };
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        // Exactly LOW_CALL_THRESHOLD → NOT a prune candidate (strict <).
        assert_eq!(parsed["prune_candidates"], serde_json::json!([]));
    }

    #[tokio::test]
    async fn registered_tool_with_calls_is_not_listed_as_unused() {
        let provider = ToolUsageProvider::new(FakeSource {
            snap: UsageSnapshot {
                total_calls: 10,
                by_tool: vec![make_stats("symbols", 10)],
                ..Default::default()
            },
            registered: vec!["symbols".into()],
        });
        let ResourceBytes::Text(json) = provider.read(URI).await.unwrap() else {
            panic!()
        };
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["unused_tools"], serde_json::json!([]));
        // And no prune candidate either (10 >= threshold).
        assert_eq!(parsed["prune_candidates"], serde_json::json!([]));
    }
    /// The door's rows are reported apart, with their own count: `total_calls` is MCP calls only,
    /// so the headline never counts a call the MCP server did not record.
    #[tokio::test]
    async fn door_rows_are_reported_apart_from_the_mcp_total() {
        let provider = ToolUsageProvider::new(FakeSource {
            snap: UsageSnapshot {
                total_calls: 197,
                by_tool: vec![make_stats("symbols", 197)],
                door_calls: 3,
                door: vec![make_stats("call:doc", 3)],
            },
            registered: vec!["symbols".into(), "doc".into()],
        });
        let ResourceBytes::Text(json) = provider.read(URI).await.unwrap() else {
            panic!()
        };
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["total_calls"], 197);
        let names: Vec<&str> = parsed["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["symbols"], "tools[] holds MCP tools only");
        assert_eq!(parsed["door_calls"], 3);
        assert_eq!(parsed["door"][0]["name"], "call:doc");
        assert_eq!(parsed["door"][0]["calls"], 3);
        // The door's `call:doc` row must not mask that `doc` was never called over MCP.
        assert_eq!(parsed["unused_tools"], serde_json::json!(["doc"]));
        assert_eq!(parsed["prune_candidates"], serde_json::json!([]));
    }
    /// The real source, not a fake: rows from a `usage.db` reach the report with the door apart.
    /// A mutation that zeroes `door_calls` or empties `door` in the adapter is invisible to
    /// every test that hands the provider a ready-made snapshot.
    #[tokio::test]
    async fn the_agent_source_carries_the_door_rows_into_the_snapshot() {
        let dir = tempfile::TempDir::new().unwrap();
        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        for tool in ["symbols", "symbols", "call:doc", "call:doc", "call:doc"] {
            conn.execute(
                "INSERT INTO tool_calls (tool_name, called_at, latency_ms, outcome, overflowed)
                 VALUES (?1, datetime('now'), 10, 'success', 0)",
                [tool],
            )
            .unwrap();
        }
        drop(conn);
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();

        let snap = AgentUsageSource::new(agent, vec![]).snapshot("30d").await;

        assert_eq!(snap.total_calls, 2, "the total is MCP calls only");
        assert_eq!(snap.by_tool.len(), 1);
        assert_eq!(snap.by_tool[0].tool, "symbols");
        assert_eq!(snap.door_calls, 3);
        assert_eq!(snap.door.len(), 1);
        assert_eq!(snap.door[0].tool, "call:doc");
        assert_eq!(snap.door[0].calls, 3);
    }

    /// A source may still hand `call:<tool>` or `native:<Tool>` rows to `tools[]` (the real source
    /// puts them in `door`): `call:doc` and `native:Read` are not tools a prompt-surface review can
    /// prune, and listing one beside the registered tools would send the reader to a name nothing
    /// registers.
    #[tokio::test]
    async fn a_door_row_is_listed_in_tools_but_is_not_a_prune_candidate() {
        let provider = ToolUsageProvider::new(FakeSource {
            snap: UsageSnapshot {
                total_calls: 203,
                by_tool: vec![
                    make_stats("symbols", 197),
                    make_stats("call:doc", 2), // below threshold, but not a tool
                    make_stats("native:Read", 2), // below threshold, but not a tool
                    make_stats("edit_code", 2),
                ],
                ..Default::default()
            },
            registered: vec!["symbols".into(), "edit_code".into(), "doc".into()],
        });
        let ResourceBytes::Text(json) = provider.read(URI).await.unwrap() else {
            panic!()
        };
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["prune_candidates"], serde_json::json!(["edit_code"]));
        let names: Vec<&str> = parsed["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert!(
            names.contains(&"call:doc"),
            "the door's row stays visible: {names:?}"
        );
        // `doc` itself was never called over MCP in this window, so it is unused: the door's
        // row must not mask that.
        assert_eq!(parsed["unused_tools"], serde_json::json!(["doc"]));
    }

    /// The recorder is mounted on the MCP server boundary, so every count in this
    /// report is a count over codescout MCP calls only. A zero for a native tool
    /// would otherwise read as "never used" rather than "never recorded".
    /// docs/issues/archive/2026-09-01-tool-call-recorder-cannot-see-the-arm-under-evaluation.md
    const EXPECTED_SCOPE: &str = "codescout MCP calls only; native Read, Edit and Write are \
        recorded apart as native:<Tool> rows when the codescout box at hook ran; native Grep, Glob, \
        Bash, Agent and WebFetch are not recorded";

    #[tokio::test]
    async fn report_names_the_recorder_scope_beside_the_counts() {
        // Populated AND empty snapshots: the scope must sit beside a zero as
        // much as beside a non-zero count, which is the misleading case.
        for snap in [
            UsageSnapshot::default(),
            UsageSnapshot {
                total_calls: 10,
                by_tool: vec![make_stats("symbols", 10)],
                ..Default::default()
            },
        ] {
            let provider = ToolUsageProvider::new(FakeSource {
                snap,
                registered: vec!["symbols".into()],
            });
            let ResourceBytes::Text(json) = provider.read(URI).await.unwrap() else {
                panic!()
            };
            let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed["scope"], EXPECTED_SCOPE);
            // Per member, not just "the field is non-empty": every omitted
            // native tool is named.
            let scope = parsed["scope"].as_str().unwrap();
            for native in ["Read", "Grep", "Glob", "Bash", "Agent", "WebFetch"] {
                assert!(scope.contains(native), "scope must name {native}: {scope}");
            }
            assert!(scope.starts_with("codescout MCP calls only"));
        }
    }

    #[tokio::test]
    async fn non_usage_resource_does_not_carry_the_recorder_scope() {
        // Negative control: the scope belongs to the tool_calls readers. A
        // resource that never reads tool_calls must not claim it, or the field
        // would be noise attached to everything and stop being read
        // (docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md, clause 2).
        let guide = crate::mcp_resources::tool_guide::ToolGuideProvider::new(vec![]);
        let ResourceBytes::Text(text) = guide.read("doc://codescout-tool-guide").await.unwrap()
        else {
            panic!()
        };
        assert!(
            !text.contains("MCP calls only") && !text.contains("are not recorded"),
            "tool-guide must not carry the recorder scope"
        );
    }
}
