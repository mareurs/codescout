import re, sys
from datetime import datetime
from collections import defaultdict

kv = re.compile(r'(\w+)=("(?:[^"\\]|\\.)*"|\S+)')
P = lambda s: datetime.strptime(s, "%Y-%m-%dT%H:%M:%S%z").timestamp()
D = lambda t: datetime.fromtimestamp(t).strftime("%m-%d")
T = lambda t: datetime.fromtimestamp(t).strftime("%m-%d %H:%M:%S")
STALE = 360 * 60

size = {}  # slot -> (mb, t)
def pool(t, drop_stale):
    return sum(mb for mb, ts in size.values() if not drop_stale or t - ts <= STALE)

peak = {}                     # day -> (gib, time)  (fresh-only)
peak_raw = {}
adm = []                      # (t, pool_before_mb, own_mb, who, slot)
timeline = []                 # events of 25 Nov window
for line in open(sys.argv[1], errors="replace"):
    if "tier=disk" not in line:
        continue
    d = {k: v.strip('"') for k, v in kv.findall(line)}
    ev, slot = d.get("event"), d.get("slot")
    if ev not in ("lease", "sample", "end") or slot is None:
        continue
    mb = d.get("own_end_mb") if ev == "end" else d.get("own_mb")
    if mb is None:
        continue
    t = P(d["ts"])
    if ev == "lease":
        before = sum(m for s, (m, ts) in size.items() if s != slot and t - ts <= STALE)
        adm.append((t, before, int(mb), d.get("who"), slot))
    size[slot] = (int(mb), t)
    for store, drop in ((peak, True), (peak_raw, False)):
        tot = pool(t, drop)
        day = D(t)
        if tot > store.get(day, (0, 0))[0]:
            store[day] = (tot, t)
    if "11-25 20:0" <= T(t)[:10] <= "11-25 20:5" and ev == "lease":
        timeline.append((T(t), d.get("who"), slot, int(mb), pool(t, True)))

print("daily peak of reconstructed pool total (GiB, slots seen in last 6 h | all slots ever seen):")
for day in sorted(peak):
    print(f"  {day}: {peak[day][0]/1024:6.1f} at {T(peak[day][1])[6:]}  | {peak_raw[day][0]/1024:6.1f}")

print("\n25 Nov 20:00-20:59 lease starts: time, who, slot, own MiB, pool total after lease (MiB)")
for r in timeline:
    print(" ", r)

RC, RW = 32 * 1024, 3 * 1024
print("\nAdmissions refused by a pool cap C: pool_before + own + growth reserve > C (reserve cold 32 GiB else 3 GiB)")
print("cap(GiB)  refused/of  per-day")
for C in (64, 96, 128, 160):
    ref = [a for a in adm if a[1] + a[2] + (RC if a[2] < 1024 else RW) > C * 1024]
    c = defaultdict(int)
    for a in ref:
        c[D(a[0])] += 1
    print(f"{C:7d}  {len(ref):5d}/{len(adm)}  {dict(sorted(c.items()))}")
