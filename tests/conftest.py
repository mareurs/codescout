"""Shared pytest setup for tests/.

An agy (Antigravity CLI) shell exports ANTIGRAVITY_CONVERSATION_ID, a native session root
(bundled/session_context.py). Leaked into a test, it conflicts with the Claude or Codex id the
test sets, so it is removed here once; a test that needs agy sets these variables itself.
"""
import os

for _name in ("ANTIGRAVITY_CONVERSATION_ID", "ANTIGRAVITY_SOURCE_METADATA"):
    os.environ.pop(_name, None)
