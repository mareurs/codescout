"""Overlay a transport-bound live prefix on one native history, never a cached batch."""
from dataclasses import replace
from pathlib import Path
from codex_history import _native_mcp_operation
from native_provenance import ProofError, MAX_STREAM_BYTES, _json, _regular, _require, verify_checkpoint
from native_provenance_fence import verify_fence
from native_provenance_policy import certify_execution, is_foreground_formatter
from provenance_records import CoverageGap, HistoryBatch

_OPAQUE_REASONS = {
    "opaque Codex custom-tool wrapper; inner execution is not recoverable",
    "unsupported Codex tool or orchestration wrapper",
}

def apply_checkpoint(path, batch, environ, root):
    if not environ.get("CODESCOUT_NATIVE_PROVENANCE"):
        return batch
    try:
        # Only the exact history captured by this invocation may borrow its proof.
        candidate = _json(environ["CODESCOUT_NATIVE_PROVENANCE"])
        _require(isinstance(candidate,dict), "native certificate is not an object")
        checkpoint = candidate.get("checkpoint")
        _require(isinstance(checkpoint,dict) and isinstance(checkpoint.get("identity"),dict),
                 "native checkpoint identity is missing")
        if checkpoint["identity"].get("history") != str(path):
            return batch
        certificate = verify_fence(environ,root)
        native = {"root":environ.get("CODEX_SESSION_ID"),"thread":environ.get("CODEX_THREAD_ID")}
        prefix = verify_checkpoint(checkpoint,native,path,certificate["invocation_id"])
        with _regular(path) as stream:
            raw = stream.read(MAX_STREAM_BYTES+1)
        _require(len(raw) <= MAX_STREAM_BYTES and raw.endswith(b"\n"), "native history is oversized or truncated")
        rows = []
        for number,line in enumerate(raw.splitlines(),1):
            row = _json(line)
            _require(isinstance(row,dict), "native history contains a nonobject")
            rows.append((number,row))
        execution = certify_execution(prefix,rows)
        removable = set()
        for number,row in rows:
            payload = row.get("payload")
            if row.get("type") == "response_item" and isinstance(payload,dict) and payload.get("call_id") in execution.wrapper_call_ids:
                removable.add(f"{path}:{number}")
        additions = []
        by_id = {op.source_id:op for op in batch.operations}
        for receipt,actual,result in execution.operations:
            if actual["tool"] == "run_command":
                _require(_no_shell_spawn(result)
                         or _completed_verified_formatter(receipt, actual, result, root),
                         "prior shell effects are not fully recoverable")
                # A no-spawn receipt adds no effects. A verified formatter only
                # rewrites already-owned files. Neither adds an owner to the proof.
                continue
            cwd = Path(receipt["cwd"])
            _require(cwd.is_absolute(), "native operation cwd is not absolute")
            item = {"id":receipt["call_id"],"server":"codescout","tool":actual["tool"],
                    "arguments":actual["arguments"],"status":"completed","result":result}
            op,reason = _native_mcp_operation({"thread_id":native["thread"],"item":item},None,
                native["root"],native["thread"],None,False,cwd)
            _require(op is not None and not reason, "actual MCP operation is unsupported")
            previous = by_id.get(op.source_id)
            if previous is not None:
                _require((previous.name,previous.input,previous.cwd,previous.outcome) ==
                         (op.name,op.input,op.cwd,op.outcome), "native operation replay conflicts with history")
            else:
                additions.append(op)
        # Verify the same live lease/generation after reading every artifact.
        verify_fence(environ,root)
        gaps = [gap for gap in batch.gaps if not
                (gap.source_id in removable and gap.reason in _OPAQUE_REASONS)]
        return HistoryBatch(batch.operations+additions,gaps)
    except (ProofError,OSError,ValueError,TypeError,KeyError,UnicodeError,RecursionError) as error:
        return HistoryBatch(list(batch.operations),list(batch.gaps)+[
            CoverageGap(str(path),f"native execution checkpoint refused: {error}",root)])


def _no_shell_spawn(result):
    # Only the server's metadata in the journaled MCP result attests to this.
    metadata = result.get("_meta")
    proof = metadata.get("codescout/noShellSpawn") if isinstance(metadata, dict) else None
    return proof == {"version": 1} and type(proof["version"]) is int

def _completed_verified_formatter(receipt, actual, result, root):
    if not is_foreground_formatter(actual) or result.get("isError") is not False:
        return False
    metadata = result.get("_meta")
    proof = metadata.get("codescout/verifiedFormatter") if isinstance(metadata, dict) else None
    if (not isinstance(proof, dict) or set(proof) != {"version", "call_id", "root"}
            or type(proof["version"]) is not int or proof["version"] != 1
            or proof["call_id"] != receipt["call_id"] or proof["root"] != str(root)):
        return False
    try:
        primary = result["content"][0]
        if primary["type"] != "text":
            return False
        payload = _json(primary["text"])
    except (ProofError, KeyError, IndexError, TypeError):
        return False
    return isinstance(payload, dict) and type(payload.get("exit_code")) is int and payload["exit_code"] == 0
