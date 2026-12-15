---
kind: entry
status: fixed-verified
title: create_file(path=@ack_*) answers wrote_to=<project root> and rel_path=@ack_* after it wrote the approved file outside the root; the answer does not name the file it wrote
closed: 2026-12-15
created: 2026-12-14
entry_kind: friction
friction_kind: other
log:
- '2026-12-14 inbox created codescout:433dbe4f-1485-47a2-af23-2eafe7b47989'
- '2026-12-15 inbox -> fixed-verified codescout:83b5217b-1abc-4949-81c7-2d2c5fed9f4c'
session: 433dbe4f-1485-47a2-af23-2eafe7b47989
severity: low
status_since: 2026-12-15
tool: create_file
---

## Evidence (auto)

- row 603870 · call:box · - · 2026-12-14 14:09:52.516 · exit code 2: find --meaning searches one box; give its key: codescout box <key> find --meaning <text>

## Closed

Fixed in 371cecbe4 (fix 5b8d45cde): call_content now names the file of the kept input for path=@ack_*, so the answer no longer carries rel_path=@ack_*; abs_path names the approved file. Test: an_approved_write_names_the_file_of_its_handle_and_not_the_handle. Not changed on purpose: wrote_to still names the checkout the call resolved against (annotate_write_root is a measured notice, not a path claim; abs_path says where the file landed).
