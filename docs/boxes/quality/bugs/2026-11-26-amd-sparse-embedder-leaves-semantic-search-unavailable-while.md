---
kind: entry
status: wontfix
title: AMD sparse embedder leaves semantic search unavailable while its router stays running
anchors:
- docker-compose.yml sha256:5cd7065ef1dbb10682c2caf76a4801dfee54e3f962d8b1d59881096d55273003
closed: 2026-12-13
created: 2026-11-26
entry_kind: bug
last_observed: 2026-11-26
log:
- '2026-11-26 open created codescout:anonymous'
- '2026-11-26 open -> zombie codescout:53f71e3d-995b-49aa-b209-d7250eae3d57'
- '2026-12-13 zombie -> wontfix codescout:e9c710d3-2133-418f-9ac9-90446b88c0c1'
severity: med
status_since: 2026-12-13
unverified: What caused the Python ROCm backend to stop or fail is unverified.
---

## Summary

The running `codescout-sparse-amd` container on the AMD host is unhealthy. Codescout semantic search fails when the TEI router cannot connect to its sparse embedding backend. The same failure occurs when calling the sparse endpoint directly.

## Symptom

`semantic_search` failed on repeated calls:

> stack search failed: embed sparse status 424: {"error":"Backend error: Server error: error trying to connect: Connection refused (os error 111)","error_type":"Backend"}

Workspace activation, text search and symbol lookup succeeded in the same Codex session.

## Reproduction

On the affected AMD retrieval stack, run these read-only probes:

```sh
./scripts/retrieval-stack.sh ps
docker top codescout-sparse-amd -eo pid,ppid,stat,comm
curl -sS -i http://127.0.0.1:48084/health
curl -sS -i http://127.0.0.1:48084/embed_sparse \
  -H 'Content-Type: application/json' -d '{"inputs":"async fn cancel()"}'
```

The repository revision during the follow-up probe was `d04e1032bb9719c0c11e5594e454503ebc5e5836`. The affected image was `codescout/sparse-amd:tei-1588129f93`.

## Root cause

The failing boundary is TEI router → model backend. The router logs `backend_grpc_client` connection refused, and `docker top` listed only `docker-init` and the TEI router. The container stays running even with the model backend unavailable. `docker-compose.yml:352` declares the service, and the health check at line 417 exercises the failing sparse endpoint. The reason for the backend's absence remains unverified.

## Evidence

- Direct HTTP returned 503 at `/health` and 424 with the same connection-refused error at `/embed_sparse`.
- Compose reported the sparse service unhealthy and Qdrant and the dense service healthy. Docker inspect reported an unhealthy state, zero restarts and `OOMKilled=false`. That flag describes the container and does not establish why an individual backend process is absent.
- `docs/manual/src/concepts/sparse-amd.md` describes a Python backend startup and frames `/health` as router-only. The observed 503 shows that this image can also report an unhealthy backend through `/health`.

## Follow-up on the backend loss

The current container started at 2026-11-25 10:44:13 UTC. Its logs show the Python backend reported ready at 10:44:21 UTC, so this instance initially launched the model backend successfully.

On 2026-11-26 UTC, host `journalctl -k` recorded the first amdgpu graphics-ring timeout in the inspected window at 08:04:31.960, then a GPU reset beginning at 08:04:42.726. TEI logged a gRPC transport error at 08:04:42.860 and its first connection refusal in this container lifetime at 08:04:42.865. The kernel logged “GPU reset succeeded, trying to resume” at 08:04:49.727. The sparse backend was still unavailable in later direct requests.

The reset immediately precedes the transport failure. The available logs do not identify the Python process's exit or what triggered the GPU reset. At follow-up, the container's `memory.events` and `memory.events.local` both reported zero `oom_kill` events.

## Recovery observation

The next read-only check found `codescout-sparse-amd` healthy, with Docker reporting a new start at 2026-11-26 09:26:34 UTC. The direct `/health` and `/embed_sparse` requests both returned 200, and the sparse request returned a JSON list. Replaying `semantic_search(query="CodeScoutServer call_tool_inner route MCP tool call handler", limit=2)` through the same Codex session returned the target in `src/server.rs`.

This records service recovery. The sparse router had already restarted when the probe ran. The cause of the original outage and any automatic recovery behavior remain open.

## Why sparse inference stayed unavailable

The retained `docker logs --timestamps` and kernel journal were compared for 2026-11-24 00:00 UTC through 2026-11-26 16:14 UTC. For the sparse router start at 2026-11-25 10:44 UTC, the first logged gRPC connection refusal was at 2026-11-26 08:04:42.865 UTC, 139 ms after the latest preceding `GPU reset begin!` message for device `0000:04:00.0`. The last recorded refusal before the next start was at 09:26:28.666 UTC. The next backend became ready at 09:26:48.754 UTC and logged no connection refusals in the rest of the inspected window. The journal does not identify the backend exit mechanism or who initiated the later container restart.

The running container uses Docker's `unless-stopped` policy, and the host's Swarm state is inactive. The Compose health check reports the failed sparse inference while the TEI router stays alive. Docker's standalone restart policy acts on container exit. [Docker restart policies](https://docs.docker.com/engine/containers/start-containers-automatically/) · [Docker health checks](https://docs.docker.com/reference/dockerfile/#healthcheck)

A disposable local `redis:7-alpine` container ran only a shell with a simulated worker and the same restart policy. The health check initially passed. When the worker marker disappeared, Docker reported `running / unhealthy` and restart count 0. The first restart was observed only after the shell exited on its timer. The probe used no network or GPU and removed the container and its anonymous volume. This isolates the restart-policy behavior from the GPU fault.

## Fix

Pending.

## Tests added

None for this filing. Direct HTTP and the live MCP query were exercised. A regression check needs to distinguish router liveness from successful sparse embedding after loss of the model backend.

## Resume

Re-checked 2026-11-26 19:21 UTC on HEAD 79e37d6ef: the container started 09:26:34 UTC is healthy, `/health` and `/embed_sparse` return 200, `docker logs` shows 0 connection refusals since 09:27 UTC, and the kernel journal shows no GPU reset since. The bug is not reproduced, so it is `zombie`. Option held back: a watchdog that restarts the container when it turns unhealthy, because `unless-stopped` acts only on container exit. Take it after a second outage that follows a GPU reset.

Capture the model backend's startup or exit evidence when reproducing under its launcher. Verify recovery with a real sparse request and the same MCP semantic search.

## Closed

Closed by the operator on 2026-12-13: a one-off event that has not recurred and cannot be reproduced. Reopen it as a new entry if it happens again.
