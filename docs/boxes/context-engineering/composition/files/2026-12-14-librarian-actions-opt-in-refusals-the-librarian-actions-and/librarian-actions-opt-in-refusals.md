## librarian(action=...) — Reference
<!-- serves: librarian.reindex, librarian.link_scan, librarian.doctor, librarian.audit_doc_refs, librarian.context, librarian.tracker_design, librarian.legibility_scan -->

A derived-index checkout has the line `/.codescout/derived.db*` in its root `.gitignore`.
On a checkout that has not, `find`, `get`, `state_at`, `graph`, `event_list`,
`context`, `link_scan`, `workspace_state_at` and `audit_doc_refs`
at `project` scope are refused with that line to add (no repository: `git init` hint);
`tracker_design` is refused when it lists. With no project they are refused at every scope, and
so is `doctor`. `doctor` and `status` report the state of a checkout that has not opted in, and
`reindex` refuses when no target has opted in.
At `umbrella` and `all` scope `find`, `context` and `workspace_state_at` read the opted-in members, name the others in `hints.not_opted_in`, and refuse when none has opted in (`context` `all`: own, umbrella, roots).

