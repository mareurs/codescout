---
kind: entry
status: open
title: 'A-61: repeated command overflow names how to read its buffer'
created: 2026-11-28
entry_kind: audit
log:
- '2026-11-28 open created codescout:anonymous'
status_since: 2026-11-28
---

**Artifact:** The generic buffered run_command response in src/tools/run_command/output.rs, for CLI JSON obtained through MCP.

**Symptom:** In a disposable Git project, the same doc.find request returned 125 rows. Direct codescout call doc wrote 19076 bytes as complete JSON. MCP doc returned an @tool reference with a usable json_path and continued on the same handle. Through run_command, the first CLI overflow included 5092 bytes of automatic guide blocks and the repeat only a 2778-byte envelope with a preview and @cmd reference. The repeat did not tell the caller which call could read the stored output.

**Gap:** The short stdout preview announces its elision and names output_id. The recipe for recovering structured stdout depends on one-time guide delivery. A grep of single-line JSON returns the whole matching line, so the result is clipped again instead of selecting the requested field.

**Move:** Add one measured hint immediately after output_id on the generic buffered summary when stdout is present. Name the actual ref in read_file for text and jq for complete JSON. Keep the hint inside the existing byte-budget calculation and leave direct CLI JSON intact.

**Prediction and acceptance rule:** The installed release (6337d4aec) fails the repeat-foreground overflow probe because the text route is absent. A candidate passes only if the repeat envelope, with zero guide blocks, names its own ref in both routes; read_file can read a slice and following the jq recipe recovers the field absent from the preview; the large stdout response still stays on its original @cmd handle, with no second buffer. Run the run_command and command-summary suites for budget and routing regressions.

**Eval status:** Deterministic base response observed, candidate pending. The experiment measures instructions delivered and executable recovery steps, not agent adherence.

**Confidence:** High for the response contract if those controls pass. The unrelated foreground emission of the Background jobs section is outside this patch.
