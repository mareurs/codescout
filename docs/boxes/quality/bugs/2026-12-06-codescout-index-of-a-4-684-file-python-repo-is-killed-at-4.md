---
kind: entry
status: fixed
title: codescout index of a 4,684-file Python repo is killed at 4 GB and takes 13-21 min on 8-16 CPUs
closed: 2026-12-07
created: 2026-12-06
entry_kind: bug
log:
- '2026-12-06 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-07 open -> fixed codescout:932ac8e9-8d09-4045-a04b-882f544e2e6a'
severity: medium
status_since: 2026-12-07
unverified: full 52,546-chunk Docker re-run on /agno awaits rebuilding harbor-eval-data/bundle/bin/codescout; verified on 512 real agno chunks and on codescout source files
---

**What happened:** On 2026-12-06, `codescout index -p /agno` (codescout 76794ee76, `--features local-embed`, default model `local:AllMiniLML6V2Q`, backend sqlite-vec) ran in the image of Harbor task `agno-agi__agno-8148` (4,684 tracked files):

| CPUs | Memory limit | Result | Wall time | cgroup `memory.peak` |
|---|---|---|---|---|
| 1 | 4 GB | `Killed` | 1,047 s | not read |
| 8 | 16 GB | 52,546 chunks added | 1,273 s | 16,785,125,376 B |
| 16 | 24 GB | 52,546 chunks added | 792 s | not read; `docker stats` showed 14.5 GiB |

That is about 41 chunks/s at 8 CPUs and 66 chunks/s at 16 CPUs. The 8-CPU run overlapped two Harbor trials on the same host.

**Caveat:** `memory.peak` and `docker stats` count page cache, so the 16.8 GB peak is not the process's own memory. The kill at 4 GB is the stronger signal, because the kernel reclaims page cache before it kills a process; I did not read the kernel log to confirm an OOM kill.

**Why it matters:** a Harbor trial gets 1 CPU and 4 GB, so the code-intel arm cannot build its index in the trial, and `search_by_description` returns nothing there. The eval kit now builds each index outside the trial (`prebuild_index.sh`). A user who opens a medium repository on a laptop meets the same cost.

**Not yet known:** which stage holds the memory (chunking, the embedder's batches, sqlite-vec writes), and whether 52,546 chunks for 4,684 files is the intended chunk count (`chunk_target=1200`).

**Evidence:** `/home/marius/work/claude/harbor-eval-data/index-probe-8cpu.log`, `index-logs/agno-agi__agno-8148.log`; [[2026-12-06-harbor-smoke-on-swe-rebench-07-2026-the-code-intel-arm-runs]].

## Closed

Fixed in `270fc2857` (patch-id `bdf23ef4dd2e`) on `experiments`.

**Root cause (measured):**
- The 52,546 chunks for `agno` (4,381 indexable files, 30.0 MB total text, avg 571.7 chars, max 1,200 chars, ~52% `< 500` chars) are normal for AST chunking at `chunk_target=1200`, and the resulting `sqlite-vec` DB is only 154 MB on disk.
- The multi-GB process RSS (`VmHWM`, not page cache) came from `LocalEmbedder::embed` (`crates/codescout-embed/src/local.rs`) forwarding `sync.rs`'s entire `DEFAULT_FLUSH_BATCH=256` batch directly into a single `fastembed::TextEmbedding::embed(owned, None)` call.
- `AllMiniLML6V2Q` (`Xenova/all-MiniLM-L6-v2`) has `model_max_length=512`, `QuantizationMode::Dynamic`, and `PaddingStrategy::BatchLongest`: one long chunk in a 256-chunk batch padded all 256 sequences to 512 tokens, allocating `O(batch * seq_len^2)` attention buffers inside ONNX Runtime's CPU `BFCArena` (which retains its high-water mark for the session's lifetime).
- Live measurements on 512 real chunks from `agno.db` (`AllMiniLML6V2Q`, 8 CPUs):
  - `batch=256` (before): **`15,098.2 MiB` `VmHWM`**, `18.6 ch/s` (`27.50 s`), plus `DynamicQuantizeLinear` cosine drift vs `batch=1` (`min=0.966`, `mean=0.992`).
  - `batch=1` (after): **`141.7 MiB` `VmHWM`** (**106.5x less RAM**), `46.1 ch/s` (`11.11 s`, **2.48x faster**), bit-for-bit match (`cos=1.0`) with `embed_query`.
- Live measurements on 162 chunks (`codescout/src/memory/mod.rs`, release binary):
  - 1 CPU: `B=256` took `4,976.9 MiB` in `47.05 s` (`3.4 ch/s`) → `B=1` took **`164.9 MiB`** in `9.98 s` (`16.2 ch/s`, **30.2x less RAM, 4.7x faster**).
  - 8 CPUs: `B=256` took `5,051.4 MiB` in `5.56 s` → `B=1` took **`233.9 MiB`** in `2.81 s` (`57.7 ch/s`).
- Live measurements on non-quantized `AllMiniLML6V2` (256 real `agno` chunks, 8 CPUs): `batch=256` took `2,548.0 MiB` (`38.3 ch/s`) → length-sorted `batch=8` took **`270.7 MiB`** (`61.7 ch/s`, **9.4x less RAM, 1.6x faster**).

**Fix:**
- `LocalEmbedder::embed` (`crates/codescout-embed/src/local.rs`) now partitions inputs through `embed_in_micro_batches` (length-sorted, order-restoring): `micro_batch = 1` for `QuantizationMode::Dynamic` models (`AllMiniLML6V2Q`, `NomicEmbedTextV15Q`, `from_dir`) and `micro_batch = 8` for `Static`/`None` models (`AllMiniLML6V2`, `JinaEmbeddingsV2BaseCode`, `BGESmallENV15`), while keeping `sync.rs`'s `flush_batch=256` so SQLite still commits 256 chunks per transaction.

**Verification & remaining note:**
- `codescout-embed` tests: `57 passed; 0 failed` (with `--features local-embed`) plus all 5 live ONNX tests against `models--Xenova--all-MiniLM-L6-v2` (including `from_dir_multi_text_batch_matches_single_text_embeddings` asserting bit-for-bit parity with single-text `embed`); `rustfmt --check`, `cargo clippy -p codescout-embed --all-targets` (default + `--features local-embed`), and `cargo check --lib -p codescout` all exit 0.
- Remaining CPU scaling limit: single-session `fastembed` (`with_intra_threads(available_parallelism())` under one `Mutex`) saturates near 4 CPUs on `AllMiniLML6V2Q` (`42.4 ch/s` at 4 CPUs vs `42.9 ch/s` at 8 CPUs vs `44.8 ch/s` at 16 CPUs); indexing 52,546 chunks now stays under ~250 MiB RSS even on 1 CPU, though wall time on 1 CPU remains CPU-bound (~50 min at ~17 ch/s).
