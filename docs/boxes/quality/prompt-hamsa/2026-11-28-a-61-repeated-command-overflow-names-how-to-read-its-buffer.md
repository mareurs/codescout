---
kind: entry
status: held
title: 'A-61: repeated command overflow names how to read its buffer'
closed: 2026-11-28
created: 2026-11-28
entry_kind: audit
log:
- '2026-11-28 open created codescout:anonymous'
- '2026-11-28 open -> held codescout:anonymous'
status_since: 2026-11-28
---

**Artifact:** The generic buffered run_command response in src/tools/run_command/output.rs, for CLI JSON obtained through MCP.

**Symptom:** In a disposable Git project, the same doc.find request returned 125 rows. Direct codescout call doc wrote 19076 bytes as complete JSON. MCP doc returned an @tool reference with a usable json_path and continued on the same handle. Through run_command, the first CLI overflow included 5092 bytes of automatic guide blocks and the repeat only a 2778-byte envelope with a preview and @cmd reference. The repeat did not tell the caller which call could read the stored output.

**Gap:** The short stdout preview announces its elision and names output_id. The recipe for recovering structured stdout depends on one-time guide delivery. A grep of single-line JSON returns the whole matching line, so the result is clipped again instead of selecting the requested field.

**Move:** Add one measured hint immediately after output_id on the generic buffered summary when stdout is present. Name the actual ref in read_file for text and jq for complete JSON. Keep the hint inside the existing byte-budget calculation and leave direct CLI JSON intact.

**Prediction and acceptance rule:** The installed release (6337d4aec) fails the repeat-foreground overflow probe because the text route is absent. A candidate passes only if the repeat envelope, with zero guide blocks, names its own ref in both routes; read_file can read a slice and following the jq recipe recovers the field absent from the preview; the large stdout response still stays on its original @cmd handle, with no second buffer. Run the run_command and command-summary suites for budget and routing regressions.

**Eval status:** Deterministic base response observed, candidate pending. The experiment measures instructions delivered and executable recovery steps, not agent adherence.

**Confidence:** High for the response contract if those controls pass. The unrelated foreground emission of the Background jobs section is outside this patch.

## Closed

Verified on feat/buffer-recovery-hint at 88421b9462960541b573d69239517270f879c83a (patch-id 22f1ab2f934fb8376ac57bc80e07a33cc5c4902e). The installed baseline probe failed at the repeat-run standalone recovery assertion. The worktree binary returned one response block on the second overflow, and the hint named the new @cmd handle. The read_file route returned a bounded text view and the jq recipe selected the title absent from the preview. The jq response was 418 bytes. Grep matched the original single-line JSON but the result was clipped to 9876 response bytes and the requested title was still absent. These measurements are MCP text content bytes for that fixture, not tokens or a fleet estimate. Direct CLI JSON still returned 125 rows, and the direct MCP @tool result kept its usable json_path and pagination.

All 619 targeted Rust tests passed. A first run found two old assertions requiring hint to be absent on a buffered result; they now check the declared recovery route and retain the existing buffer assertions. Foreground guide delivery was not changed. The first overflow still emitted a 2119-byte Background jobs section in the fixture. Agent adherence was not measured. Integration is pending.
