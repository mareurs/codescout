"""What agents do with the hot view: per collection, how often its entries are touched after the block showed them.

Counts only. A session touches an entry when the full key, or the key without its date and cut at 28
characters, occurs in an input of one of its tool calls after the start block. A session touches a
collection when its address occurs there.
"""
import collections, glob, json, os, re, sys, time

SLUG = "-home-marius-work-claude-codescout"
SINCE = sys.argv[1] if len(sys.argv) > 1 else "2026-12-02"
VIEW = re.compile(r"^hot view: (\S+) \(docs/boxes/([^)]+)\): (\d+) of (\d+) hot", re.M)
ENTRY = re.compile(r"^- \[\[([^\]]+)\]\]", re.M)

shown = collections.Counter()          # collection -> sessions that saw a view of it
entries_shown = collections.Counter()  # collection -> entry lines shown (sum over sessions)
touched_entry = collections.Counter()  # collection -> shown entries touched (strict)
touched_loose = collections.Counter()
touched_coll = collections.Counter()   # collection -> sessions that touched the collection
sessions_with_view = 0
sessions_total = 0
demand = collections.Counter()         # collection -> sessions (any) that touched it
per_session_bytes = []

for p in glob.glob(os.path.expanduser(f"~/.claude*/projects/{SLUG}/*.jsonl")):
    if os.path.getmtime(p) < time.mktime(time.strptime(SINCE, "%Y-%m-%d")):
        continue
    views, inputs, start, entry = {}, [], None, None
    with open(p, errors="replace") as fh:
        for line in fh:
            d = json.loads(line)
            entry = entry or d.get("entrypoint")
            start = start or d.get("timestamp")
            a = d.get("attachment") or {}
            if a.get("type") == "hook_additional_context" and a.get("hookEvent") == "SessionStart" and not views:
                c = a.get("content")
                text = "\n".join(x for x in c if isinstance(x, str)) if isinstance(c, list) else str(c or "")
                if "HOT VIEW (codescout hot-view" in text:
                    per_session_bytes.append(len(text))
                    for m in VIEW.finditer(text):
                        seg = text[m.end(): text.find("\nhot view:", m.end()) if text.find("\nhot view:", m.end()) > 0 else len(text)]
                        views[m.group(2)] = ENTRY.findall(seg)
            c = (d.get("message") or {}).get("content")
            if d.get("type") == "assistant" and isinstance(c, list):
                for b in c:
                    if b.get("type") == "tool_use":
                        inputs.append(json.dumps(b.get("input") or {}))
    if entry not in ("cli", "claude-desktop") or not start or start < SINCE or len(inputs) < 3:
        continue
    sessions_total += 1
    blob = "\n".join(inputs)
    for coll in set(re.findall(r"docs/boxes/([a-z-]+/[a-z-]+)", blob)) | {k for k in re.findall(r"codescout box (?:--project \S+ )?([a-z-]+/[a-z-]+)", blob)}:
        demand[coll] += 1
    if not views:
        continue
    sessions_with_view += 1
    for coll, keys in views.items():
        shown[coll] += 1
        entries_shown[coll] += len(keys)
        if coll in blob:
            touched_coll[coll] += 1
        for k in keys:
            loose = re.sub(r"^\d{4}-\d\d-\d\d-", "", k)[:28]
            if k in blob:
                touched_entry[coll] += 1
            if loose in blob:
                touched_loose[coll] += 1

print(f"since {SINCE}: interactive sessions with 3+ tool calls {sessions_total}; with the hot view {sessions_with_view}; "
      f"block chars median {sorted(per_session_bytes)[len(per_session_bytes)//2] if per_session_bytes else 0}")
print(f"{'collection':46} sess  ent/sess  coll-touched  entry-strict  entry-loose  (demand: sessions touching it at all)")
for coll in sorted(shown, key=lambda c: -shown[c]):
    n, e = shown[coll], entries_shown[coll]
    print(f"{coll:46} {n:4}  {e/n:7.1f}  {touched_coll[coll]:4} ({100*touched_coll[coll]/n:3.0f}%)  {touched_entry[coll]:4} ({100*touched_entry[coll]/e if e else 0:4.1f}%)  {touched_loose[coll]:4} ({100*touched_loose[coll]/e if e else 0:4.1f}%)   {demand[coll]}")
print("\ncollections touched by sessions, never shown by the view:")
for coll, n in demand.most_common():
    if coll not in shown and n >= 3:
        print(f"  {coll:46} {n}")
