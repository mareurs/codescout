## docs/trackers/ — Backing Store, Not a Docs Folder

`docs/trackers/` is the librarian's backing store. **Do not `read_file` a tracker there:**
a raw read returns the whole file where `doc(get)` returns one section. Find it with
`doc(action="find", semantic="…")`, then read it with `doc(action="get", id=…, full=true)` or
one section with `heading="## Foo"`. A box collection (`docs/boxes/<box>/<collection>/`) is read with
`codescout box <box>/<collection>` (its rules) and `codescout box <box>/<collection> show <entry>`.

---

