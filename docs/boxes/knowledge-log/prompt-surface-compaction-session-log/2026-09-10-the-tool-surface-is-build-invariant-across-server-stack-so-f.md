---
kind: entry
status: done
title: the tool surface is build-invariant across server-stack, so F-11's debug-binary figure is citable for the live one
closed: 2026-09-10
created: 2026-09-10
entry_kind: win
status_since: 2026-09-10
archived: 2026-12-01
---

## W-18 — the tool surface is build-invariant across server-stack, so F-11's debug-binary figure is citable for the live one

**Observed:** `scripts/probe_tool_surface.py`'s `--binary` defaults to `target/debug/codescout`
(`:165`), and `cargo test --lib` runs default features. The live MCP binary is neither: `cargo rb`
is `build --release --features server-stack,local-embed` (`.cargo/config.toml`), and
`~/.cargo/bin/codescout` symlinks to `target/release/codescout`. So `F-11`'s measurement was taken
against a build no session runs, on a feature set `CLAUDE.md` warns about by name — *"the default
lane is VACUOUS for `server-stack`… green here is silence about code the running binary uses."*

**Scouted after a `cargo rb` + `/mcp` reconnect, both binaries probed at the same instant:**

| build | tools | desc | schema | annot | TOTAL | prose | machine |
|---|---|---|---|---|---|---|---|
| `target/release` (`server-stack,local-embed`, live) | 21 | 7060 | 49479 | 757 | 57296 | 37625 | 19671 |
| `target/debug` (default features) | 21 | 7060 | 49479 | 757 | 57296 | 37625 | 19671 |

**Identical on every dimension — the advertised surface is BUILD-INVARIANT across that feature
set.** The two flags add a vector backend and an embedder; neither registers a tool nor widens a
schema.

**Three controls, because a confirming result is what a broken instrument also returns.** Identical
numbers are exactly what *"`--binary` is ignored and both runs probed one binary"* would produce,
and that alternative is a priori likelier than the finding. (1) `--binary` is honoured: a bogus path
exits 1 with `FileNotFoundError` rather than silently falling back. (2) The two files are genuinely
different — distinct `sha256sum`, 332 MB vs 64 MB. (3) Tool count read independently of the byte
totals: 21 both sides. Without control 1 in particular this entry would be an artifact wearing the
shape of a finding.

**Counterfactual — narrow, and no defect is claimed.** What changes is the *citability* of `57296`.
Before the scout it was a number from a build nobody runs, and a reader applying this repo's own
server-stack warning would have been right to distrust it; `F-11` quotes it as the post-collapse
surface, which is a claim about the served binary. Cost: two probe runs and three controls. The
scout also caught an omission `F-11` could not have disclosed on its own — it stated no build
provenance at all, and a reader had no way to supply it.

**What this does NOT establish.** Only the **advertised** surface — `tools/list` over stdio. Nothing
about runtime behaviour under `server-stack`, where `VectorBackend::resolve()` defaults to Qdrant
and the hybrid sparse+reranker path is live; that lane is CI's `test-server-stack` and this probe
cannot see it. Build-invariance of a wire payload is not feature-parity. It is also one observation
at one commit, not a standing guarantee — a tool registered behind `#[cfg(feature = "server-stack")]`
would break it silently and nothing here would notice.

**Valid:** dated 2026-09-10

**Rests on:** `.cargo/config.toml`'s `rb` alias; `scripts/probe_tool_surface.py`:165 for the default
binary; `CLAUDE.md` § *Development Commands* for the server-stack vacuity warning;
`prompt-surface-compaction-session-log:F-11`, whose figure this qualifies.

**Index row:** | W-18 | 2026-09-10 | med | Probe the binary that is actually SERVED, not the one the script defaults to — then control for the instrument having ignored your choice | `F-11`'s figure was measured on `target/debug` under default features while the live binary is `cargo rb` (`server-stack,local-embed`), so it would have been a default-lane number quoted about a server-stack binary — which CLAUDE.md warns against by name. Identical results would ALSO be produced by `--binary` being ignored, so the finding rests on the bogus-path control rather than on the agreement | validated |
