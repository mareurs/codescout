## doc — Event Log
<!-- serves: doc.event_create, doc.event_list -->

Events are immutable and anchored to git commits. Before non-trivial work on an artifact
(a revision, a supersession, a status flip) record an `intent`; when it ends, a `verdict`
whose `resolves_intent_event_id` names it (`confirmed`, `refuted`, `partial` or
`abandoned`). A `reviewed` event says the artifact still matches reality. Skip `intent` for
a mechanical edit no future reader would ask about.

