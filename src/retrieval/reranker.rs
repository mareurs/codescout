use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub struct RerankerHttp {
    base: String,
    client: reqwest::Client,
    protocol: Protocol,
    model_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Tei,
    Infinity,
}

impl Protocol {
    fn from_env() -> Self {
        match std::env::var("CODESCOUT_RERANKER_PROTOCOL")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "infinity" | "cohere" | "llama-server" | "llama_server" | "llamacpp" => Self::Infinity,
            _ => Self::Tei,
        }
    }
}

#[derive(Serialize)]
struct TeiRerankReq<'a> {
    query: &'a str,
    texts: &'a [String],
    raw_scores: bool,
}

#[derive(Deserialize)]
struct TeiRerankItem {
    index: usize,
    score: f32,
}

#[derive(Serialize)]
struct InfinityRerankReq<'a> {
    query: &'a str,
    documents: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<&'a str>,
}

#[derive(Deserialize)]
struct InfinityRerankResp {
    results: Vec<InfinityRerankItem>,
}

#[derive(Deserialize)]
struct InfinityRerankItem {
    index: usize,
    relevance_score: f32,
}

/// Assemble and validate a dense score vector from `(index, score)` pairs returned
/// by TEI or Infinity. Rejects out-of-range indices, duplicate indices, and partial
/// responses so a malformed reranker payload degrades honestly instead of silently
/// stamping `0.0` scores as `RerankOutcome::Applied`.
fn assemble_rerank_scores(
    expected_len: usize,
    items: impl IntoIterator<Item = (usize, f32)>,
) -> Result<Vec<f32>> {
    let mut scores = vec![0.0_f32; expected_len];
    let mut seen = vec![false; expected_len];
    let mut seen_count = 0usize;
    for (index, score) in items {
        if index >= expected_len {
            anyhow::bail!(
                "rerank response index {index} out of range for {expected_len} candidate(s)"
            );
        }
        if seen[index] {
            anyhow::bail!("rerank response contains duplicate index {index}");
        }
        seen[index] = true;
        scores[index] = score;
        seen_count += 1;
    }
    if seen_count != expected_len {
        anyhow::bail!(
            "rerank response incomplete: got {seen_count} of {expected_len} candidate score(s)"
        );
    }
    Ok(scores)
}

impl RerankerHttp {
    pub fn new(base: impl Into<String>) -> Self {
        let protocol = Protocol::from_env();
        let model_id = std::env::var("CODESCOUT_RERANKER_MODEL").ok();
        Self::with_protocol(base, protocol, model_id)
            .with_read_timeout(crate::retrieval::transport::read_timeout_from_env())
    }

    /// Construct without reading process env vars.
    ///
    /// Use this from tests and any caller that wants explicit control over
    /// the reranker protocol and model id. `new()` is the env-reading
    /// convenience for production callers.
    pub fn with_protocol(
        base: impl Into<String>,
        protocol: Protocol,
        model_id: Option<String>,
    ) -> Self {
        crate::install_default_crypto_provider();
        Self {
            base: base.into(),
            client: crate::retrieval::transport::client(std::time::Duration::from_secs(
                crate::retrieval::transport::DEFAULT_READ_TIMEOUT_SECS,
            )),
            protocol,
            model_id,
        }
    }
    /// Rebuild the HTTP client with a different read timeout. Builder-style, and
    /// the exact counterpart of `EmbedderHttp::with_read_timeout` — the reranker
    /// leg had the same unbounded-wait defect, since `reqwest::Client::new()`
    /// sets no timeout of any kind.
    ///
    /// `new()` supplies the operator's `CODESCOUT_HTTP_READ_TIMEOUT_SECS` or the
    /// default; `with_protocol` stays free of ambient config so tests are not a
    /// function of the developer's shell.
    pub fn with_read_timeout(mut self, read_timeout: std::time::Duration) -> Self {
        self.client = crate::retrieval::transport::client(read_timeout);
        self
    }

    pub async fn rerank(&self, query: &str, texts: &[String]) -> Result<Vec<f32>> {
        let url = format!("{}/rerank", self.base);
        match self.protocol {
            Protocol::Tei => {
                let body = TeiRerankReq {
                    query,
                    texts,
                    raw_scores: false,
                };
                let items: Vec<TeiRerankItem> = self
                    .client
                    .post(&url)
                    .json(&body)
                    .send()
                    .await
                    .context("rerank send")?
                    .error_for_status()
                    .context("rerank status")?
                    .json()
                    .await
                    .context("rerank json")?;
                assemble_rerank_scores(
                    texts.len(),
                    items.into_iter().map(|it| (it.index, it.score)),
                )
            }
            Protocol::Infinity => {
                let body = InfinityRerankReq {
                    query,
                    documents: texts,
                    model: self.model_id.as_deref(),
                };
                let resp: InfinityRerankResp = self
                    .client
                    .post(&url)
                    .json(&body)
                    .send()
                    .await
                    .context("rerank send")?
                    .error_for_status()
                    .context("rerank status")?
                    .json()
                    .await
                    .context("rerank json")?;
                assemble_rerank_scores(
                    texts.len(),
                    resp.results
                        .into_iter()
                        .map(|it| (it.index, it.relevance_score)),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn tei_and_infinity_accept_complete_out_of_order_responses() {
        let texts = vec!["doc0".to_string(), "doc1".to_string()];

        let mut tei_server = mockito::Server::new_async().await;
        tei_server
            .mock("POST", "/rerank")
            .with_status(200)
            .with_body(r#"[{"index":1,"score":0.9},{"index":0,"score":0.2}]"#)
            .create_async()
            .await;
        let tei = RerankerHttp::with_protocol(tei_server.url(), Protocol::Tei, None);
        assert_eq!(tei.rerank("q", &texts).await.unwrap(), vec![0.2, 0.9]);

        let mut inf_server = mockito::Server::new_async().await;
        inf_server
            .mock("POST", "/rerank")
            .with_status(200)
            .with_body(
                r#"{"results":[{"index":1,"relevance_score":0.9},{"index":0,"relevance_score":0.2}]}"#,
            )
            .create_async()
            .await;
        let inf = RerankerHttp::with_protocol(inf_server.url(), Protocol::Infinity, None);
        assert_eq!(inf.rerank("q", &texts).await.unwrap(), vec![0.2, 0.9]);
    }

    #[tokio::test]
    async fn tei_rejects_empty_partial_duplicate_and_out_of_range_responses() {
        let texts = vec!["doc0".to_string(), "doc1".to_string()];
        let cases = [
            ("empty", r#"[]"#, "incomplete"),
            ("partial", r#"[{"index":0,"score":0.7}]"#, "incomplete"),
            (
                "duplicate",
                r#"[{"index":0,"score":0.7},{"index":0,"score":0.8}]"#,
                "duplicate",
            ),
            (
                "out_of_range",
                r#"[{"index":0,"score":0.7},{"index":2,"score":0.8}]"#,
                "out of range",
            ),
        ];
        for (label, body, expected_msg) in cases {
            let mut server = mockito::Server::new_async().await;
            server
                .mock("POST", "/rerank")
                .with_status(200)
                .with_body(body)
                .create_async()
                .await;
            let client = RerankerHttp::with_protocol(server.url(), Protocol::Tei, None);
            let err = client
                .rerank("q", &texts)
                .await
                .expect_err(&format!("TEI {label} response must fail"));
            let msg = format!("{err:#}");
            assert!(
                msg.contains(expected_msg),
                "TEI {label}: expected `{expected_msg}` in `{msg}`"
            );
        }
    }

    #[tokio::test]
    async fn infinity_rejects_empty_partial_duplicate_and_out_of_range_responses() {
        let texts = vec!["doc0".to_string(), "doc1".to_string()];
        let cases = [
            ("empty", r#"{"results":[]}"#, "incomplete"),
            (
                "partial",
                r#"{"results":[{"index":1,"relevance_score":0.7}]}"#,
                "incomplete",
            ),
            (
                "duplicate",
                r#"{"results":[{"index":1,"relevance_score":0.7},{"index":1,"relevance_score":0.8}]}"#,
                "duplicate",
            ),
            (
                "out_of_range",
                r#"{"results":[{"index":0,"relevance_score":0.7},{"index":5,"relevance_score":0.8}]}"#,
                "out of range",
            ),
        ];
        for (label, body, expected_msg) in cases {
            let mut server = mockito::Server::new_async().await;
            server
                .mock("POST", "/rerank")
                .with_status(200)
                .with_body(body)
                .create_async()
                .await;
            let client = RerankerHttp::with_protocol(server.url(), Protocol::Infinity, None);
            let err = client
                .rerank("q", &texts)
                .await
                .expect_err(&format!("Infinity {label} response must fail"));
            let msg = format!("{err:#}");
            assert!(
                msg.contains(expected_msg),
                "Infinity {label}: expected `{expected_msg}` in `{msg}`"
            );
        }
    }
}
