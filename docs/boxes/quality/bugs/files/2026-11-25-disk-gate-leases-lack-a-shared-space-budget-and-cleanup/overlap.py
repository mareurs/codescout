import re, sys
from datetime import datetime

kv = re.compile(r'(\w+)=("(?:[^"\\]|\\.)*"|\S+)')
P = lambda s: datetime.strptime(s, "%Y-%m-%dT%H:%M:%S%z").timestamp()
starts, L = {}, []
for line in open(sys.argv[1], errors="replace"):
    if "tier=disk" not in line:
        continue
    d = {k: v.strip('"') for k, v in kv.findall(line)}
    ev = d.get("event")
    if ev not in ("lease", "end") or "pid" not in d:
        continue
    key = (d["pid"], d.get("slot"))
    if ev == "lease":
        starts[key] = dict(t0=P(d["ts"]), own=int(d.get("own_mb", 0)),
                           free0=int(d.get("free_mb", 0)), who=d.get("who"), slot=d.get("slot"))
    elif key in starts:
        s = starts.pop(key)
        s["t1"] = P(d["ts"])
        s["growth"] = int(d.get("growth_mb", 0))
        s["peak_growth"] = int(d.get("peak_own_mb", s["own"])) - s["own"]
        s["minfree"] = int(d.get("min_free_mb", s["free0"]))
        s["cold"] = s["own"] < 1024
        L.append(s)
L.sort(key=lambda s: s["t0"])
print("closed disk leases:", len(L), "unclosed:", len(starts))
hour = lambda t: datetime.fromtimestamp(t).strftime("%m-%d %H:%M")

# concurrency at each lease start (others still running)
conc, conc_cold = [], []
for s in L:
    act = [o for o in L if o is not s and o["t0"] <= s["t0"] < o["t1"]]
    s["act"] = act
    conc.append(len(act) + 1)
    conc_cold.append(sum(o["cold"] for o in act) + (1 if s["cold"] else 0))
def dist(xs):
    from collections import Counter
    c = Counter(xs)
    return " ".join(f"{k}:{c[k]}" for k in sorted(c))
print("concurrent leases at lease start (incl. new):", dist(conc))
print("concurrent COLD leases at lease start      :", dist(conc_cold))

# lowest free space seen during any lease
low = sorted(L, key=lambda s: s["minfree"])[:5]
print("lowest min_free_mb in a lease (GiB):")
for s in low:
    print(f"  {hour(s['t0'])} {s['who']} slot {s['slot']} min_free={s['minfree']/1024:.1f} GiB, concurrent={len(s['act'])+1}")

# policy simulation: refuse when free0 - sum(reserve of others) - reserve(new) < H
RC, RW = 32 * 1024, 3 * 1024
res = lambda s: RC if s["cold"] else RW
print(f"\nPolicy: refuse at lease start if free0 - sum(reserve active) - reserve(new) < H; reserve cold={RC//1024} GiB warm={RW//1024} GiB (flat, conservative)")
print("H(GiB)  refused  of  | refused whose lease really saw free<H  | refused that never went below H+reserve-slack")
for H in (30, 50, 75, 100, 150):
    Hm = H * 1024
    ref = [s for s in L if s["free0"] - sum(res(o) for o in s["act"]) - res(s) < Hm]
    real = [s for s in ref if s["minfree"] < Hm]
    print(f"{H:6d}  {len(ref):7d}  {len(L)}  | {len(real):6d}                                   | {len(ref)-len(real)}")

# how many leases a H=50 policy would refuse per day, cold ones only
from collections import Counter
for H in (50, 100):
    Hm = H * 1024
    ref = [s for s in L if s["free0"] - sum(res(o) for o in s["act"]) - res(s) < Hm]
    c = Counter(datetime.fromtimestamp(s["t0"]).strftime("%m-%d") for s in ref)
    print(f"refusals per day at H={H}:", dict(sorted(c.items())))
