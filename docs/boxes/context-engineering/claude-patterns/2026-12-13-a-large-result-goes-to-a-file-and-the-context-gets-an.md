---
kind: entry
status: open
title: A large result goes to a file, and the context gets an envelope with a summary, a table of contents and the path
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: disclosure
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: researcher/research; session-bridge/post_notice
status_since: 2026-12-13
surface: server-instructions
---

**Valid:** dated 2026-12-13

**Quote:** `researcher`: "When report > PROGRESSIVE_DISCLOSURE_CHARS (default 4000 chars), full report saved to … and compact envelope returned: { summary, toc, path, word_count, hint }". `post_notice`: "put long detail in a tracker or file and cite it in `refs`."

**Pattern:** a size threshold, then an envelope. The agent reads the part it needs by path.

**codescout:** has. `read_file`: "Large output → @file_* buffer"; `run_command`: "Large output → @cmd_* refs".
