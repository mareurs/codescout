"""The live control's codescout marker must be text the server instructions carry.

`tools/setup-ab-eval/live_control.py` decides whether a captured system prompt holds codescout's
server instructions by `marker in system`. The instructions' first line lives in
`src/prompts/source.md`; when it was shortened the marker went false and nothing failed. The
control is read as text, not imported: it imports the study's docker helpers.
"""
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def test_the_live_controls_codescout_marker_is_in_the_server_instructions():
    control = (ROOT / "tools" / "setup-ab-eval" / "live_control.py").read_text(encoding="utf-8")
    found = re.search(r'"codescout_instructions":\s*"([^"]+)"', control)
    assert found, "live_control.py has no codescout_instructions marker"
    source = (ROOT / "src" / "prompts" / "source.md").read_text(encoding="utf-8")
    assert found.group(1) in source, (
        f"the marker {found.group(1)!r} is not in src/prompts/source.md: the live control "
        "would report the server instructions missing from every capture"
    )
