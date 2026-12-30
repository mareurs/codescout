---
kind: entry
status: fixed
title: codescout start aborts when the system has no CA certificates and [embeddings].url is set, also for an http:// url
closed: 2026-12-30
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:46cdbba8-110b-45da-857b-94a43c02f8ca'
- '2026-12-30 open -> landed codescout:46cdbba8-110b-45da-857b-94a43c02f8ca'
- '2026-12-30 landed -> fixed codescout:46cdbba8-110b-45da-857b-94a43c02f8ca'
severity: med
status_since: 2026-12-30
---

## Reproduction

In a project whose `.codescout/project.toml` has `[embeddings].url = "http://127.0.0.1:9/v1"`:

`SSL_CERT_FILE=/nonexistent SSL_CERT_DIR=/nonexistent codescout start --project <dir>` and one `initialize` line on stdin.

Measured 2026-12-30 on the release binary of 15:24, one variable at a time:

| url set | CA certificates | result |
|---|---|---|
| yes | yes | `initialize` answered |
| yes | no | rc 134, `initialize` not answered |
| no | no | `initialize` answered |

The same abort in a `bwrap --unshare-all --clearenv` sandbox that binds no `/etc/ssl`; with `/etc/ssl` and `/etc/ca-certificates` bound, the server answers.

## Cause

`panicked at src/retrieval/transport.rs:40: static reqwest client configuration is always valid: reqwest::Error { kind: Builder, source: General("No CA certificates were loaded from the system") }`

1. `CodeScoutServer::from_parts_with_env` asks `Agent::project_status`, which calls `check_has_index`, `RetrievalClient::from_env`, `build_embedder_for_url`, `EmbedderHttp::new`, `transport::client`.
2. reqwest 0.13 builds the TLS verifier in `ClientBuilder::build`, whatever the scheme of the later request. `rustls-platform-verifier` 0.6.2 (`verification/others.rs:108`) returns an error when the system store is empty.
3. `transport::client` calls `.expect(...)`. Its comment says that no runtime-dependent failure exists; that is false. The release profile has `panic = "abort"`, so the whole server ends, although `check_has_index` treats every error as "not indexed".

`crates/codescout-embed/src/remote.rs` `build_client` has the same `.expect` ("failed to build HTTP client"); not reached in the reproduction, read only.

## Impact

Any container or sandbox without a CA bundle and with an embedder url: no codescout tool at all, for a client that the start needs only for a status line. On 2026-12-30 it hit 4 of 4 real runs of a sandboxed helper agent, twice each (8 cores). The panic text of those 8 is lost, because `.codescout` was a tmpfs there; the match is by command, mounts, thread (`main`) and time (1 to 2 s after the start).

## Fix, proposed, not tested

When `build()` fails, build the client again with `tls_certs_only` and no certificate: `http://` works, and `https://` fails at the request with a certificate error that `check_has_index` already handles. Both `.expect` sites. Test: the reproduction above as an integration test.

## Fix provenance

- **SHA:** `a7e73897e1159ab4a471dd06badf7ca3a0eeec88` (`experiments`)
- **patch-id:** `bbe1958d11c4b50a0b7e226b076f23db88b13b83`

## Closed

Fixed as proposed: `build_http_client` in `crates/codescout-embed/src/remote.rs` builds the client again with no trusted certificate, and all HTTP clients go through it (both `.expect` sites, `probe_ollama`, the ceiling probe). The abort in `remote.rs`, only read before, was reproduced by the red test.

Tests, red before the fix and green after: `tests/start_without_ca.rs`, `every_client_speaks_plain_http_without_system_ca_certificates`. Measured on a debug build of the fix: in the bwrap sandbox without CA folders the server answers `initialize` and a `symbols` call; against a local TLS server, a client without roots ends the handshake with `unknown ca`, and one that trusts the certificate completes it.

Not in the running release binary until the next `./scripts/rb.sh`.
