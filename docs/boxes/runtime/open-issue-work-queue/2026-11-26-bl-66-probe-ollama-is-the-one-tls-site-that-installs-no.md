---
kind: entry
status: done-archived
title: 'BL-66: `probe_ollama` is the one TLS site that installs no crypto provider'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-66
**Task:** `probe_ollama` is the one TLS construction site in either tree that installs no crypto provider, and its failure is reported as "Ollama is not reachable"
**Status:** done-archived
**Status note:** **done, archived** — `1909e5f0`, patch-id `90c1612bcd948c09e0fd373be2e754134bf9a463`. Fourth instance of the root/crate asymmetry, found by enumerating call sites of `install_default_crypto_provider` rather than by pairwise diff — `probe_ollama` has no root twin. **The reproduction falsified three premises of this row.** It **panics** inside `ClientBuilder::build()` rather than returning `Err`, so the "Ollama is not reachable" misreport described here is unreachable code and never prints; the URL scheme is irrelevant, so plain `http://localhost:11434` panics identically; and severity was `low` on an operator-with-TLS theory when in fact **every external consumer aborts at zero configuration**. (a) shipped; (b) dropped, its premise being the false one
**Bug:** [[2026-08-30-probe-ollama-is-the-one-tls-site-that-installs-no-crypto-provider]]
**Phase:** 3

### BL-66 — `probe_ollama` is the one TLS site that installs no crypto provider

**Status:** done-archived — fixed 2026-08-30 (`1909e5f0`, patch-id `90c1612bcd948c09e0fd373be2e754134bf9a463`). Verified at the bytes 2026-10-01: `probe_ollama` installs the provider before any client construction (`crates/codescout-embed/src/remote.rs:688`; `:619` when first verified), guarded by its own single-test binary `crates/codescout-embed/tests/ollama_probe_installs_its_own_crypto_provider.rs`, and the process-wide install is at `src/main.rs:261` (`:253` when written). That binary is reached by the gate: its test `probing_a_dead_port_reports_it_rather_than_aborting_the_process` printed `ok` in the 2026-10-01 gate run.
**Valid:** dated 2026-10-01
**Rests on:** `docs/issues/archive/2026-08-30-probe-ollama-is-the-one-tls-site-that-installs-no-crypto-provider.md` (`a7af9964a16e8056`).

Found by taking up a peer's recommendation to audit other root/crate pairs for the
asymmetry behind the two bugs fixed on 2026-08-30 — the short-response panic and the
status-error classifier hijack. The audit's other pairs came back clean, and are worth
recording as such: the dense transport is now delegated so the pair no longer exists;
the sparse leg is root-only; `is_https_or_loopback` is duplicated but byte-identical in
logic, with root's coverage gap closed by `28bb6e8a`; the chunker is delegated; and the
`read_timeout` port that [[resume-embedding-transport-stages-1-3:ET-4]] predicted T6 would regress **did** happen, landing both
bounds in the crate with a comment explaining that neither subsumes the other and a test
that fails if `.read_timeout()` is removed.

The one asymmetry left is not a duplicated pair at all, which is why the pairwise audit
nearly missed it. `probe_ollama` bypasses `build_client` and is the only TLS construction
site in either tree that does not install the crypto provider first — found by
enumerating call sites of `install_default_crypto_provider` and noticing which
client-builder was absent from the list. `OLLAMA_HOST` is operator-controlled and may be
`https://`; the probe runs **before** `RemoteEmbedder::ollama`, so it is the first
handshake, and with `rustls-no-provider` it fails. The caller then reports *"Ollama is not
reachable … Start Ollama"*, which misdiagnoses the cause and prescribes a remedy that
cannot work.

codescout's own binary is immune because `main.rs:261` installs the provider at startup,
process-globally. That immunity is the *mechanism*, not a mitigation: root's behaviour is
what hides the gap, so the crate ships it to every external consumer while the one caller
that would notice is shielded — the same structure as the other two instances.

**It also contradicts [[resume-embedding-transport-stages-1-3:ET-4]]'s stated direction.** That entry reads *"root's copy is the one
missing the guard, both times"*, and treats deleting root's duplicate as the remedy. All
three instances found on 2026-08-30 have the crate as the deficient side, so the drift is
bidirectional and [[resume-embedding-transport-stages-1-3:ET-4]]'s "audit each pair before deleting" caveat is the load-bearing part
of it rather than a footnote.

**Next (historical — done, see Status; this was the plan before the fix):** run the reproduction (a consumer binary depending only on the crate, no provider
install of its own, `OLLAMA_HOST=https://…`) before choosing between (a), (b) and (c) — it
decides whether rustls surfaces a distinguishable provider error at all.
