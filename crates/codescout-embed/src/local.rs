//! Local CPU embedding via fastembed-rs (ONNX Runtime).
//!
//! Two ways to get weights:
//! - [`LocalEmbedder::new`] / [`LocalEmbedder::new_blocking`]: model strings
//!   use fastembed's `EmbeddingModel` variant names directly, e.g.
//!   `local:JinaEmbeddingsV2BaseCode` or `local:BGESmallENV15Q`. Models are
//!   downloaded on first use to `<user cache dir>/codescout/fastembed`
//!   (`FASTEMBED_CACHE_DIR` overrides it; `HF_HOME`, when set, replaces BOTH — fastembed's
//!   `pull_from_hf` prefers it over the directory it is given) —
//!   requires network on that first use.
//! - [`LocalEmbedder::from_dir`]: loads AllMiniLM-L6-v2-Q weights already
//!   present on disk — no hf-hub, no network, works offline. See
//!   [`MODEL_FILE`] for the expected on-disk layout and its model-identity
//!   caveat.

use anyhow::Result;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::Embedding;

/// Weights layout expected by [`LocalEmbedder::from_dir`]. Values match
/// fastembed's own registry entry for AllMiniLM-L6-v2 (quantized) — wrong
/// values here yield plausible, silently wrong vectors.
///
/// `from_dir` assumes the directory holds AllMiniLM-L6-v2-Q weights
/// specifically — nothing here checks model identity. A different model
/// whose snapshot directory happens to use the same five filenames (e.g.
/// `BAAI/bge-small-en-v1.5`, also a 384-dim BERT model, but wanting
/// `Pooling::Cls` + `QuantizationMode::Static` instead of `Mean`/`Dynamic`)
/// will load without error and produce silently wrong vectors. There is no
/// cheap runtime discriminator for this (architecture/`hidden_size` checks
/// cannot tell the two models apart), and **no test in this file catches
/// it either** — that residual risk is real and unguarded.
///
/// What the tests below DO guard, precisely:
/// - `local::tests::from_dir_pooling_and_quantization_match_the_hub_registry`
///   asserts the two hardcoded constants in `from_dir_blocking` equal what
///   fastembed's own registry independently picks for `AllMiniLML6V2Q` — a
///   drift-detector for *this file*, assuming the directory genuinely holds
///   AllMiniLM-L6-v2-Q weights.
/// - `local::tests::from_dir_matches_the_hub_path_for_the_same_model`
///   additionally observes `Pooling` (only — not `QuantizationMode`) at
///   runtime by comparing real embedding output between the hub and dir
///   paths.
///
/// Neither test — nor any config.json check, per prior review — can see a
/// wrong *model* sitting in the directory under a correct filename layout.
pub const MODEL_FILE: &str = "onnx/model_quantized.onnx";
pub const REQUIRED_TOKENIZER_FILES: [&str; 4] = [
    "tokenizer.json",
    "config.json",
    "special_tokens_map.json",
    "tokenizer_config.json",
];

/// Pooling + quantization `from_dir_blocking` applies, copied by hand from
/// fastembed's own registry entry for AllMiniLM-L6-v2-Q. Factored out to a
/// named constant — rather than inlined as a literal in the struct literal
/// below — specifically so
/// `local::tests::from_dir_pooling_and_quantization_match_the_hub_registry`
/// can read the SAME value `from_dir_blocking` consumes and compare it
/// against the registry's independently-computed answer. A test that
/// instead hardcoded its own copy of `Some(Pooling::Mean)` would only
/// re-assert the registry against itself — it would not notice if this
/// constant were edited to something else, since it would never read this
/// constant at all. (Caught by mutation-testing an earlier draft of that
/// test: changing this line's value to `QuantizationMode::Static` left a
/// registry-literal-based version of the test green.)
const LOCAL_MODEL_POOLING: Option<fastembed::Pooling> = Some(fastembed::Pooling::Mean);
const LOCAL_MODEL_QUANTIZATION: fastembed::QuantizationMode = fastembed::QuantizationMode::Dynamic;

/// True when `dir` directly holds the five expected weight files.
fn holds_weights(dir: &Path) -> bool {
    dir.join(MODEL_FILE).exists()
        && REQUIRED_TOKENIZER_FILES
            .iter()
            .all(|f| dir.join(f).exists())
}

/// Repair-and-continue for the common mistake of pointing `from_dir` at a
/// HuggingFace-style model-repo directory (`models--<org>--<name>/`) rather
/// than the `snapshots/<hash>/` directory one level below it, where the
/// actual weight files live. Descends exactly one `snapshots/<hash>` level
/// from the directory it is given — it does NOT walk further down from a
/// true HuggingFace cache root (`~/.cache/huggingface/hub/`, where
/// `<root>/snapshots` does not exist); the caller must already point at the
/// specific model-repo directory.
///
/// Descends only when there is EXACTLY ONE snapshot holding the expected
/// files — two candidates is not one correct reading, so the given
/// directory is left alone and the caller gets the ordinary missing-file
/// error naming the directory it was given.
pub fn resolve_weights_dir(dir: &Path) -> PathBuf {
    if holds_weights(dir) {
        return dir.to_path_buf();
    }
    let snapshots = dir.join("snapshots");
    let Ok(entries) = std::fs::read_dir(&snapshots) else {
        return dir.to_path_buf();
    };
    let mut candidates: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| holds_weights(p))
        .collect();
    match candidates.len() {
        1 => {
            let found = candidates.remove(0);
            tracing::info!(
                given = %dir.display(),
                resolved = %found.display(),
                "local weights: descended into the sole snapshot directory"
            );
            found
        }
        0 => dir.to_path_buf(),
        n => {
            tracing::warn!(
                given = %dir.display(),
                candidate_count = n,
                candidates = ?candidates,
                "local weights: multiple snapshot directories hold the expected files — refusing to guess, using the given directory as-is"
            );
            dir.to_path_buf()
        }
    }
}

fn read_required(dir: &Path, rel: &str) -> Result<Vec<u8>> {
    let p = dir.join(rel);
    std::fs::read(&p).map_err(|e| anyhow::anyhow!("cannot read {} ({e})", p.display()))
}

/// Where fastembed downloads and finds model weights.
///
/// fastembed's own default is the RELATIVE path `.fastembed_cache`, so the first model load
/// of a server session created that directory in the process's working directory — beside
/// whatever the server happened to be started in, and unrelated to the project a pinned call
/// names. An explicit `FASTEMBED_CACHE_DIR` (`configured`) still wins, as it did; otherwise
/// the per-user cache directory (`user_cache`), falling back to the temp dir as
/// `heartbeat_dir` does. (fastembed itself still lets `HF_HOME` replace whatever is returned
/// here: `pull_from_hf`, `fastembed-5.13.0/src/common.rs:170`.)
///
/// Takes both inputs as arguments so a test never has to touch the process environment.
/// docs/issues/archive/2026-10-19-the-first-memory-write-creates-a-fastembed-cache-directory-in-the-servers-cwd.md
fn model_cache_dir(configured: Option<std::ffi::OsString>, user_cache: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = configured.filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    user_cache
        .unwrap_or_else(std::env::temp_dir)
        .join("codescout")
        .join("fastembed")
}

/// Maximum number of texts passed to a single `fastembed::TextEmbedding::embed` call.
///
/// `fastembed` pads every sequence in a batch to the longest sequence in that batch
/// (`PaddingStrategy::BatchLongest`, up to 512 tokens on `AllMiniLML6V2Q`) and allocates
/// ONNX Runtime attention buffers of size `O(batch * max_seq_len^2)` inside a CPU
/// `BFCArena` that retains its high-water mark for the lifetime of the session. Passing
/// `sync.rs`'s full 256-chunk flush batch into one call drove `VmHWM` to 5–15 GiB and
/// OOM-killed 4 GB containers.
///
/// - `QuantizationMode::Dynamic` (`AllMiniLML6V2Q`, `NomicEmbedTextV15Q`, ...): `1`.
///   Measured on 512 real chunks from `agno` (`AllMiniLML6V2Q`, 8 CPUs): `batch=1` drops
///   peak `VmHWM` from 15,098 MiB to 141.7 MiB (106x), speeds up indexing from 18.6 to
///   46.1 chunks/s (2.5x; ~5x on 1 CPU), and matches `embed_query`'s batch size of 1 so
///   `DynamicQuantizeLinear` suffers zero cross-chunk or padding activation drift.
/// - `QuantizationMode::None` / `Static` (`AllMiniLML6V2`, `JinaEmbeddingsV2BaseCode`, ...):
///   `8` (after sorting by length so padding stays minimal). Measured on 256 real `agno`
///   chunks (`AllMiniLML6V2`, 8 CPUs): drops peak `VmHWM` from 2,548 MiB to 270.7 MiB
///   (9.4x) while raising throughput from 38.3 to 61.7 chunks/s (1.6x).
const DYNAMIC_MICRO_BATCH: usize = 1;
const STATIC_MICRO_BATCH: usize = 8;

fn micro_batch_for(quantization: fastembed::QuantizationMode) -> usize {
    match quantization {
        fastembed::QuantizationMode::Dynamic => DYNAMIC_MICRO_BATCH,
        fastembed::QuantizationMode::Static | fastembed::QuantizationMode::None => {
            STATIC_MICRO_BATCH
        }
    }
}

/// Partition `texts` into length-sorted micro-batches of at most `micro_batch` items, run
/// `embed_batch` on each micro-batch, and restore the caller's original input order.
fn embed_in_micro_batches<T, F>(
    texts: &[String],
    micro_batch: usize,
    mut embed_batch: F,
) -> Result<Vec<T>>
where
    F: FnMut(Vec<String>) -> Result<Vec<T>>,
{
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    let batch_cap = micro_batch.max(1);
    if texts.len() <= batch_cap {
        let out = embed_batch(texts.to_vec())?;
        anyhow::ensure!(
            out.len() == texts.len(),
            "local embedder returned {} vectors for {} inputs",
            out.len(),
            texts.len()
        );
        return Ok(out);
    }

    let mut order: Vec<usize> = (0..texts.len()).collect();
    order.sort_by_key(|&i| texts[i].len());

    let mut slots: Vec<Option<T>> = (0..texts.len()).map(|_| None).collect();
    for idxs in order.chunks(batch_cap) {
        let batch: Vec<String> = idxs.iter().map(|&i| texts[i].clone()).collect();
        let out = embed_batch(batch)?;
        anyhow::ensure!(
            out.len() == idxs.len(),
            "local embedder returned {} vectors for {} inputs",
            out.len(),
            idxs.len()
        );
        for (&orig_idx, emb) in idxs.iter().zip(out) {
            slots[orig_idx] = Some(emb);
        }
    }

    slots
        .into_iter()
        .enumerate()
        .map(|(i, slot)| slot.ok_or_else(|| anyhow::anyhow!("missing embedding at index {i}")))
        .collect()
}

pub struct LocalEmbedder {
    model: Arc<Mutex<fastembed::TextEmbedding>>,
    dims: usize,
    micro_batch: usize,
}

impl LocalEmbedder {
    /// Create a new local embedder.  The heavy ONNX session creation runs on
    /// `spawn_blocking` to keep the async executor responsive.
    ///
    /// Must be called from within a Tokio runtime — `spawn_blocking` requires
    /// `Handle::current()` and panics outside one.
    pub async fn new(model_name: &str) -> Result<Self> {
        let model_name = model_name.to_string();
        tokio::task::spawn_blocking(move || Self::new_blocking(&model_name))
            .await
            .map_err(|e| anyhow::anyhow!("spawn_blocking join error: {e}"))?
    }

    fn new_blocking(model_name: &str) -> Result<Self> {
        let embedding_model = parse_model(model_name)?;
        let micro_batch = micro_batch_for(fastembed::TextEmbedding::get_quantization_mode(
            &embedding_model,
        ));
        let mut opts = fastembed::InitOptions::new(embedding_model).with_cache_dir(
            model_cache_dir(std::env::var_os("FASTEMBED_CACHE_DIR"), dirs::cache_dir()),
        );
        opts.show_download_progress = false;
        let mut model = fastembed::TextEmbedding::try_new(opts)?;
        // Derive actual dims by embedding a probe string.
        let probe = model.embed(vec!["probe".to_string()], None)?;
        let dims = probe
            .first()
            .map(|v| v.len())
            .filter(|&d| d > 0)
            .ok_or_else(|| {
                anyhow::anyhow!("fastembed probe returned empty embedding — model may be corrupt")
            })?;
        Ok(Self {
            model: Arc::new(Mutex::new(model)),
            dims,
            micro_batch,
        })
    }

    /// Load weights from a directory rather than fastembed's model enum.
    ///
    /// `dir` holds `onnx/model_quantized.onnx` plus the four tokenizer files —
    /// the `snapshots/<ref>/` level, not the cache root (a cache root is
    /// repaired; see [`resolve_weights_dir`]). Never touches the network:
    /// `try_new_from_user_defined` builds the session from bytes read here.
    ///
    /// Assumes AllMiniLM-L6-v2-Q specifically — see [`MODEL_FILE`] for why a
    /// different model with the same on-disk file layout would load without
    /// error and silently produce wrong vectors; nothing here checks model
    /// identity.
    ///
    /// Must be called from within a Tokio runtime — `spawn_blocking` requires
    /// `Handle::current()` and panics outside one.
    pub async fn from_dir(dir: &Path) -> Result<Self> {
        let dir = dir.to_path_buf();
        tokio::task::spawn_blocking(move || Self::from_dir_blocking(&dir))
            .await
            .map_err(|e| anyhow::anyhow!("spawn_blocking join error: {e}"))?
    }

    fn from_dir_blocking(dir: &Path) -> Result<Self> {
        let dir = resolve_weights_dir(dir);
        let onnx_file = read_required(&dir, MODEL_FILE)?;
        let tokenizer_files = fastembed::TokenizerFiles {
            tokenizer_file: read_required(&dir, REQUIRED_TOKENIZER_FILES[0])?,
            config_file: read_required(&dir, REQUIRED_TOKENIZER_FILES[1])?,
            special_tokens_map_file: read_required(&dir, REQUIRED_TOKENIZER_FILES[2])?,
            tokenizer_config_file: read_required(&dir, REQUIRED_TOKENIZER_FILES[3])?,
        };
        let user_model = fastembed::UserDefinedEmbeddingModel {
            onnx_file,
            external_initializers: Vec::new(),
            tokenizer_files,
            // See LOCAL_MODEL_POOLING / LOCAL_MODEL_QUANTIZATION doc comments
            // for why these come from named constants rather than inline
            // literals, and for which tests pin them and how.
            pooling: LOCAL_MODEL_POOLING,
            quantization: LOCAL_MODEL_QUANTIZATION,
            output_key: None,
        };
        let mut model = fastembed::TextEmbedding::try_new_from_user_defined(
            user_model,
            fastembed::InitOptionsUserDefined::default(),
        )
        .map_err(|e| anyhow::anyhow!("ONNX session init failed for {}: {e}", dir.display()))?;
        // Same probe the hub path uses — the model is the source of truth for
        // dimensionality, never the caller's configuration.
        let probe = model.embed(vec!["probe".to_string()], None)?;
        let dims = probe
            .first()
            .map(|v| v.len())
            .filter(|&d| d > 0)
            .ok_or_else(|| {
                anyhow::anyhow!("probe returned an empty embedding — weights may be corrupt")
            })?;
        Ok(Self {
            model: Arc::new(Mutex::new(model)),
            dims,
            micro_batch: micro_batch_for(LOCAL_MODEL_QUANTIZATION),
        })
    }
}

fn parse_model(name: &str) -> Result<fastembed::EmbeddingModel> {
    match name {
        "NomicEmbedTextV15" => Ok(fastembed::EmbeddingModel::NomicEmbedTextV15),
        "NomicEmbedTextV15Q" => Ok(fastembed::EmbeddingModel::NomicEmbedTextV15Q),
        "JinaEmbeddingsV2BaseCode" => Ok(fastembed::EmbeddingModel::JinaEmbeddingsV2BaseCode),
        "BGESmallENV15Q" => Ok(fastembed::EmbeddingModel::BGESmallENV15Q),
        "AllMiniLML6V2Q" => Ok(fastembed::EmbeddingModel::AllMiniLML6V2Q),
        // Non-quantized variants for users who want full f32 precision
        "BGESmallENV15" => Ok(fastembed::EmbeddingModel::BGESmallENV15),
        "AllMiniLML6V2" => Ok(fastembed::EmbeddingModel::AllMiniLML6V2),
        other => anyhow::bail!(
            "Unknown local model '{other}'. Supported variants:\n\
             • local:AllMiniLML6V2Q               (384d, quantized, ~22MB, recommended default)\n\
             • local:NomicEmbedTextV15Q           (768d, quantized, ~158MB, higher quality)\n\
             • local:NomicEmbedTextV15            (768d, full precision, ~547MB)\n\
             • local:JinaEmbeddingsV2BaseCode     (768d, code-specific, ~300MB)\n\
             • local:AllMiniLML6V2                (384d, full precision)\n\
             • local:BGESmallENV15Q               (384d, deprecated — GPU-only, crashes on CPU)\n\
             • local:BGESmallENV15                (384d, full precision)"
        ),
    }
}

#[async_trait::async_trait]
impl crate::Embedder for LocalEmbedder {
    fn dimensions(&self) -> usize {
        self.dims
    }

    async fn embed(&self, texts: &[&str]) -> Result<Vec<Embedding>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let owned: Vec<String> = texts.iter().map(|s| s.to_string()).collect();
        let model = Arc::clone(&self.model);
        let micro_batch = self.micro_batch;
        tokio::task::spawn_blocking(move || {
            // fastembed 5 changed embed() to &mut self — Mutex serializes access across spawn_blocking tasks.
            let mut guard = model
                .lock()
                .map_err(|e| anyhow::anyhow!("fastembed model lock poisoned: {e}"))?;
            embed_in_micro_batches(&owned, micro_batch, |batch| guard.embed(batch, None))
        })
        .await?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::Embedder;

    /// The default cache directory must not be relative to the process's working directory:
    /// fastembed's own default (`.fastembed_cache`) put a model cache next to wherever the
    /// server was started. Only the path is computed — nothing is created, and the process
    /// environment is never touched.
    #[test]
    fn model_cache_dir_defaults_to_the_user_cache_not_the_working_directory() {
        let user = std::env::temp_dir().join("user-cache");
        let got = model_cache_dir(None, Some(user.clone()));
        assert!(
            got.is_absolute(),
            "cache dir must not be cwd-relative: {got:?}"
        );
        assert_eq!(got, user.join("codescout").join("fastembed"));
        // An empty FASTEMBED_CACHE_DIR is "unset", not the empty path (which is the cwd).
        assert_eq!(model_cache_dir(Some("".into()), Some(user.clone())), got);
    }

    #[test]
    fn model_cache_dir_honours_an_explicit_override() {
        let got = model_cache_dir(
            Some("/srv/weights".into()),
            Some(PathBuf::from("/home/u/.cache")),
        );
        assert_eq!(got, PathBuf::from("/srv/weights"));
    }

    #[test]
    fn model_cache_dir_without_a_user_cache_falls_back_to_the_temp_dir() {
        let got = model_cache_dir(None, None);
        assert!(
            got.is_absolute(),
            "fallback must not be cwd-relative: {got:?}"
        );
        assert_eq!(
            got,
            std::env::temp_dir().join("codescout").join("fastembed")
        );
    }

    #[test]
    fn parse_model_unknown_name_returns_error() {
        let err = parse_model("NotARealModel").unwrap_err().to_string();
        assert!(err.contains("NotARealModel"));
        assert!(
            err.contains("JinaEmbeddingsV2BaseCode"),
            "error should list supported models"
        );
    }

    #[test]
    fn parse_model_known_names_return_ok() {
        assert!(parse_model("NomicEmbedTextV15").is_ok());
        assert!(parse_model("NomicEmbedTextV15Q").is_ok());
        assert!(parse_model("JinaEmbeddingsV2BaseCode").is_ok());
        assert!(parse_model("BGESmallENV15Q").is_ok());
        assert!(parse_model("AllMiniLML6V2Q").is_ok());
        assert!(parse_model("BGESmallENV15").is_ok());
        assert!(parse_model("AllMiniLML6V2").is_ok());
    }

    #[test]
    fn parse_model_nomic_v15_variants() {
        assert!(parse_model("NomicEmbedTextV15").is_ok());
        assert!(parse_model("NomicEmbedTextV15Q").is_ok());
    }

    #[tokio::test]
    async fn from_dir_missing_names_the_path_and_the_model_file() {
        let dir = std::path::Path::new("does/not/exist");
        let err = LocalEmbedder::from_dir(dir)
            .await
            .err()
            .expect("missing weights must error")
            .to_string();
        assert!(
            err.contains("model_quantized.onnx"),
            "error must name the model file, got: {err}"
        );
        assert!(
            err.contains("does/not/exist") || err.contains("does\\not\\exist"),
            "error must name the directory, got: {err}"
        );
    }

    /// The only test that catches a wrong tokenizer or wrong pooling: both produce
    /// a correctly-shaped, silently-wrong vector.
    ///
    /// Skips ONLY on an explicit opt-out, never on a missing file. A skip keyed on
    /// file presence is indistinguishable from a pass — which is how two tests in
    /// this repo shipped unable to fail.
    #[tokio::test]
    async fn from_dir_produces_a_stable_384d_vector() {
        if std::env::var("CODESCOUT_SKIP_ONNX_TESTS").is_ok() {
            eprintln!("SKIP from_dir_produces_a_stable_384d_vector: opt-out is set");
            return;
        }
        let dir = std::path::PathBuf::from(
            std::env::var("CODESCOUT_TEST_ONNX_DIR")
                .expect("set CODESCOUT_TEST_ONNX_DIR, or CODESCOUT_SKIP_ONNX_TESTS=1 to opt out"),
        );
        assert!(
            dir.join(MODEL_FILE).exists() || dir.join("snapshots").exists(),
            "no weights at {} — the CI seeding step did not run",
            dir.display()
        );
        let e = LocalEmbedder::from_dir(&dir)
            .await
            .expect("weights must load");
        let a = e.embed(&["fn main() {}"]).await.unwrap();
        let b = e.embed(&["fn main() {}"]).await.unwrap();
        assert_eq!(a[0].len(), 384, "AllMiniLM-L6-v2 is 384-dimensional");
        assert_eq!(
            e.dimensions(),
            384,
            "probe-derived dims must match the vector"
        );
        assert_eq!(a[0], b[0], "same input must give the same vector");
        assert!(
            a[0].iter().any(|x| *x != 0.0),
            "an all-zero vector means the session ran but produced nothing usable"
        );
    }

    /// Regression test for dynamic-quantization micro-batching: embedding a multi-text batch
    /// of mixed lengths through `AllMiniLML6V2Q` (`from_dir`) must restore original input order
    /// and produce vectors bit-for-bit identical to single-text `embed(&[text])` (no padding or
    /// cross-chunk dynamic-quantization drift).
    #[tokio::test]
    async fn from_dir_multi_text_batch_matches_single_text_embeddings() {
        if std::env::var("CODESCOUT_SKIP_ONNX_TESTS").is_ok() {
            eprintln!(
                "SKIP from_dir_multi_text_batch_matches_single_text_embeddings: opt-out is set"
            );
            return;
        }
        let dir = std::path::PathBuf::from(
            std::env::var("CODESCOUT_TEST_ONNX_DIR")
                .expect("set CODESCOUT_TEST_ONNX_DIR, or CODESCOUT_SKIP_ONNX_TESTS=1 to opt out"),
        );
        let e = LocalEmbedder::from_dir(&dir)
            .await
            .expect("weights must load");
        let long_fn = format!(
            "fn long_example() {{\n{}}}\n",
            "    let x = 1 + 2;\n".repeat(40)
        );
        let medium_fn =
            "pub fn parse_header(line: &str) -> Option<(&str, &str)> { line.split_once(':') }";
        let short_fn = "fn ok() {}";
        let batch_inputs = [long_fn.as_str(), short_fn, medium_fn, "const N: usize = 4;"];

        let batched = e.embed(&batch_inputs).await.unwrap();
        assert_eq!(batched.len(), batch_inputs.len());
        for (idx, text) in batch_inputs.iter().enumerate() {
            let single = e.embed(&[text]).await.unwrap();
            assert_eq!(
                batched[idx], single[0],
                "batched vector at index {idx} must match single-text embedding"
            );
        }
    }

    /// Hub-vs-dir **pooling** parity: `from_dir_blocking` hardcodes
    /// `Pooling::Mean`, copied by hand from fastembed's own registry entry
    /// for AllMiniLM-L6-v2-Q (see `MODEL_FILE`'s doc comment). This test
    /// proves that constant matches what fastembed's own registry
    /// independently picks, by observing it at runtime: the hub path
    /// (`LocalEmbedder::new`) derives pooling from fastembed's registry, not
    /// from our constant, so comparing hub output to `from_dir` output is
    /// non-circular (a golden vector produced by our own implementation
    /// would only prove self-consistency).
    ///
    /// This test does NOT guard `QuantizationMode` — see
    /// `from_dir_pooling_and_quantization_match_the_hub_registry` below for
    /// why output comparison can never see a wrong quantization mode here
    /// (single-text batches make `Dynamic`/`Static`/`None` byte-identical),
    /// and for the test that actually pins it.
    ///
    /// Skips ONLY on the explicit opt-out, never on a missing file — same
    /// contract as `from_dir_produces_a_stable_384d_vector` above. Needs
    /// network (hub path) AND the seeded dir, so it belongs in the same lane.
    #[tokio::test]
    async fn from_dir_matches_the_hub_path_for_the_same_model() {
        if std::env::var("CODESCOUT_SKIP_ONNX_TESTS").is_ok() {
            eprintln!("SKIP from_dir_matches_the_hub_path_for_the_same_model: opt-out is set");
            return;
        }
        let dir = std::path::PathBuf::from(
            std::env::var("CODESCOUT_TEST_ONNX_DIR")
                .expect("set CODESCOUT_TEST_ONNX_DIR, or CODESCOUT_SKIP_ONNX_TESTS=1 to opt out"),
        );
        assert!(
            dir.join(MODEL_FILE).exists() || dir.join("snapshots").exists(),
            "no weights at {} — the CI seeding step did not run",
            dir.display()
        );

        let text = "fn main() {}";
        let hub = LocalEmbedder::new("AllMiniLML6V2Q")
            .await
            .expect("hub model must load");
        let dir_embedder = LocalEmbedder::from_dir(&dir)
            .await
            .expect("dir weights must load");

        let from_hub = hub.embed(&[text]).await.unwrap();
        let from_dir = dir_embedder.embed(&[text]).await.unwrap();

        // Guard against a degenerate pass: two identical all-zero (or
        // wrong-length) vectors would satisfy the equality assert below
        // without proving anything.
        assert_eq!(from_hub[0].len(), 384, "AllMiniLM-L6-v2 is 384-dimensional");
        assert!(
            from_hub[0].iter().any(|x| *x != 0.0),
            "an all-zero vector means the session ran but produced nothing usable"
        );

        assert_eq!(
            from_hub[0], from_dir[0],
            "from_dir's hardcoded Pooling::Mean must match what fastembed's \
             own registry picks for the hub path — a mismatch means that \
             constant is wrong"
        );
    }

    /// Pins `from_dir_blocking`'s two constants (`LOCAL_MODEL_POOLING` /
    /// `LOCAL_MODEL_QUANTIZATION`) directly against fastembed's own registry
    /// for `AllMiniLML6V2Q` — no network, no weights, unskippable, and it
    /// runs in every lane that compiles this module. This is what actually
    /// guards `QuantizationMode`, which the runtime parity test above
    /// cannot: fastembed's `TextEmbedding::transform` consumes
    /// `quantization` at exactly one site, to pick a batch size (`Dynamic`
    /// -> `texts.len()`, anything else -> `DEFAULT_BATCH_SIZE`), and
    /// `LocalEmbedder::embed` always calls `.embed(_, None)` on a
    /// single-text batch — so `Dynamic`, `Static`, and `None` all produce
    /// one batch of one and byte-identical output. No output-comparison
    /// test can ever see a wrong `QuantizationMode` here; only a direct
    /// assertion against the registry can.
    ///
    /// Reads `LOCAL_MODEL_POOLING`/`LOCAL_MODEL_QUANTIZATION` — the same
    /// constants `from_dir_blocking` consumes — rather than duplicating
    /// their expected values as fresh literals here. Asserting two
    /// independently-typed literals against the registry would only prove
    /// the registry equals itself; it would not notice an edit to those
    /// constants, since it would never read them. (This is not
    /// hypothetical: an earlier draft of this test did exactly that and
    /// stayed green under a `Dynamic` -> `Static` mutation of
    /// `from_dir_blocking`'s quantization field.)
    #[test]
    fn from_dir_pooling_and_quantization_match_the_hub_registry() {
        assert_eq!(
            LOCAL_MODEL_POOLING,
            fastembed::TextEmbedding::get_default_pooling_method(
                &fastembed::EmbeddingModel::AllMiniLML6V2Q
            ),
            "LOCAL_MODEL_POOLING must match what fastembed's own registry \
             picks for AllMiniLML6V2Q"
        );
        assert_eq!(
            LOCAL_MODEL_QUANTIZATION,
            fastembed::TextEmbedding::get_quantization_mode(
                &fastembed::EmbeddingModel::AllMiniLML6V2Q
            ),
            "LOCAL_MODEL_QUANTIZATION must match what fastembed's own \
             registry picks for AllMiniLML6V2Q"
        );
    }

    #[test]
    fn resolve_weights_dir_descends_into_a_lone_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let snap = tmp.path().join("snapshots").join("deadbeef");
        std::fs::create_dir_all(snap.join("onnx")).unwrap();
        std::fs::write(snap.join(MODEL_FILE), b"not-a-real-model").unwrap();
        for f in REQUIRED_TOKENIZER_FILES {
            std::fs::write(snap.join(f), b"{}").unwrap();
        }
        assert_eq!(resolve_weights_dir(tmp.path()), snap);
    }

    #[test]
    fn resolve_weights_dir_leaves_a_direct_dir_alone() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("onnx")).unwrap();
        std::fs::write(tmp.path().join(MODEL_FILE), b"not-a-real-model").unwrap();
        for f in REQUIRED_TOKENIZER_FILES {
            std::fs::write(tmp.path().join(f), b"{}").unwrap();
        }
        assert_eq!(resolve_weights_dir(tmp.path()), tmp.path());
    }

    #[test]
    fn resolve_weights_dir_leaves_ambiguous_snapshots_alone() {
        let tmp = tempfile::tempdir().unwrap();
        for h in ["aaa", "bbb"] {
            let snap = tmp.path().join("snapshots").join(h);
            std::fs::create_dir_all(snap.join("onnx")).unwrap();
            std::fs::write(snap.join(MODEL_FILE), b"x").unwrap();
            for f in REQUIRED_TOKENIZER_FILES {
                std::fs::write(snap.join(f), b"{}").unwrap();
            }
        }
        // Two candidates is not "exactly one correct reading" — do not guess.
        assert_eq!(resolve_weights_dir(tmp.path()), tmp.path());
    }

    #[test]
    fn resolve_weights_dir_prefers_direct_weights_over_a_populated_snapshot() {
        // The direct dir holds valid weights AND has a snapshot subdirectory
        // that ALSO independently qualifies. If the early `holds_weights(dir)`
        // return were deleted or negated, this would wrongly descend into the
        // snapshot instead of stopping at `dir` — this is the discriminator a
        // bare "no snapshots/ present" case (below) cannot provide, since that
        // case returns the same `dir` value via the read_dir-error fallback
        // regardless of whether the early return exists.
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("onnx")).unwrap();
        std::fs::write(tmp.path().join(MODEL_FILE), b"direct").unwrap();
        for f in REQUIRED_TOKENIZER_FILES {
            std::fs::write(tmp.path().join(f), b"{}").unwrap();
        }
        let snap = tmp.path().join("snapshots").join("deadbeef");
        std::fs::create_dir_all(snap.join("onnx")).unwrap();
        std::fs::write(snap.join(MODEL_FILE), b"nested").unwrap();
        for f in REQUIRED_TOKENIZER_FILES {
            std::fs::write(snap.join(f), b"{}").unwrap();
        }
        assert_eq!(resolve_weights_dir(tmp.path()), tmp.path());
    }

    #[test]
    fn micro_batch_for_selects_one_for_dynamic_and_bounded_batch_for_static_or_none() {
        assert_eq!(micro_batch_for(fastembed::QuantizationMode::Dynamic), 1);
        assert_eq!(
            micro_batch_for(fastembed::QuantizationMode::Static),
            STATIC_MICRO_BATCH
        );
        assert_eq!(
            micro_batch_for(fastembed::QuantizationMode::None),
            STATIC_MICRO_BATCH
        );
        assert_eq!(
            micro_batch_for(fastembed::TextEmbedding::get_quantization_mode(
                &fastembed::EmbeddingModel::AllMiniLML6V2Q
            )),
            1
        );
        assert_eq!(
            micro_batch_for(fastembed::TextEmbedding::get_quantization_mode(
                &fastembed::EmbeddingModel::AllMiniLML6V2
            )),
            STATIC_MICRO_BATCH
        );
    }

    #[test]
    fn embed_in_micro_batches_sorts_by_length_bounds_batch_size_and_restores_order() {
        let texts: Vec<String> = [200, 5, 120, 10, 180, 3, 90, 50, 150]
            .into_iter()
            .enumerate()
            .map(|(i, len)| format!("{i:02}:{}", "x".repeat(len)))
            .collect();
        let mut seen_batches: Vec<Vec<usize>> = Vec::new();
        let out = embed_in_micro_batches(&texts, 3, |batch| {
            assert!(!batch.is_empty() && batch.len() <= 3, "got {}", batch.len());
            seen_batches.push(batch.iter().map(|s| s.len()).collect());
            Ok(batch)
        })
        .unwrap();

        assert_eq!(out, texts, "caller input order must be preserved exactly");
        assert_eq!(seen_batches.len(), 3);
        let flattened: Vec<usize> = seen_batches.into_iter().flatten().collect();
        assert!(
            flattened.windows(2).all(|w| w[0] <= w[1]),
            "micro-batches must be length-ordered to minimize padding: {flattened:?}"
        );
    }

    #[test]
    fn embed_in_micro_batches_handles_empty_single_and_unit_batch() {
        let mut calls = 0usize;
        let empty: Vec<String> = embed_in_micro_batches(&[], 1, |_| {
            calls += 1;
            Ok(vec![])
        })
        .unwrap();
        assert!(empty.is_empty());
        assert_eq!(calls, 0);

        let one = vec!["fn main() {}".to_string()];
        let out = embed_in_micro_batches(&one, 8, |b| {
            calls += 1;
            Ok(b)
        })
        .unwrap();
        assert_eq!(out, one);
        assert_eq!(calls, 1);

        // micro_batch=0 clamps to 1 rather than panicking on chunks(0); order stays intact.
        let five: Vec<String> = vec![
            "long-chunk-aaaa".into(),
            "a".into(),
            "medium-bb".into(),
            "cc".into(),
            "longest-chunk-ddddddd".into(),
        ];
        let mut unit_sizes = Vec::new();
        let out = embed_in_micro_batches(&five, 0, |b| {
            unit_sizes.push(b.len());
            Ok(b)
        })
        .unwrap();
        assert_eq!(out, five);
        assert_eq!(unit_sizes, vec![1, 1, 1, 1, 1]);
    }

    #[test]
    fn embed_in_micro_batches_rejects_arity_mismatch_and_propagates_errors() {
        let texts: Vec<String> = vec!["aaa".into(), "b".into(), "cc".into(), "dddd".into()];
        let err = embed_in_micro_batches(&texts, 2, |_| Ok(vec!["only-one".to_string()]))
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("returned 1 vectors for 2 inputs"),
            "unexpected error: {err}"
        );

        let mut seen = 0usize;
        let err = embed_in_micro_batches(&texts, 2, |b| {
            seen += 1;
            if seen == 2 {
                anyhow::bail!("onnx failed on batch 2");
            }
            Ok(b)
        })
        .unwrap_err()
        .to_string();
        assert!(err.contains("onnx failed on batch 2"), "{err}");
    }

    #[test]
    fn resolve_weights_dir_leaves_an_empty_snapshots_dir_alone() {
        // `dir` does not hold weights directly, but `snapshots/` exists and
        // has zero valid candidates inside. This must fall through to the
        // ordinary "return dir unchanged" path without panicking — a
        // `candidates.len() == 1` -> `<= 1` mutation would instead try
        // `candidates.remove(0)` on an empty Vec here and panic.
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("snapshots").join("empty")).unwrap();
        assert_eq!(resolve_weights_dir(tmp.path()), tmp.path());
    }
}
