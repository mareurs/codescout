import re, sys
kv = re.compile(r'(\w+)=("[^"]*"|\S+)')
leases = {}  # (pid, slot) -> dict
for line in open(sys.argv[1], errors="replace"):
    if "tier=disk" not in line:
        continue
    d = {k: v.strip('"') for k, v in kv.findall(line)}
    ev = d.get("event")
    if "pid" not in d or "own_mb" not in d:
        continue
    key = (d["pid"], d.get("slot"))
    if ev == "lease":
        f = int(d.get("free_mb", 0))
        leases[key] = dict(ts=d["ts"], who=d.get("who"), start=int(d["own_mb"]),
                           mx=int(d["own_mb"]), free0=f, minfree=f)
    elif ev == "sample" and key in leases:
        L = leases[key]
        L["mx"] = max(L["mx"], int(d["own_mb"]))
        if "free_mb" in d:
            L["minfree"] = min(L["minfree"], int(d["free_mb"]))
rows = [(L["ts"], L["who"], k[1], L["start"], L["mx"], L["mx"] - L["start"],
         L["free0"] - L["minfree"]) for k, L in leases.items()]
cold = [r for r in rows if r[3] < 1024]
warm = [r for r in rows if r[3] >= 1024]


def summ(name, rs):
    g = sorted(r[5] for r in rs)
    if not g:
        print(name, "none")
        return
    q = lambda p: g[min(len(g) - 1, int(p * len(g)))]
    print(f"{name}: n={len(g)} median={q(.5)} p90={q(.9)} max={g[-1]} MiB growth over lease")


print("disk leases:", len(rows), "first", rows[0][0], "last", rows[-1][0])
summ("cold (start<1GiB)", cold)
summ("warm (start>=1GiB)", warm)
print("largest 8 growths (ts, who, slot, start, max, growth, fs_free_drop):")
for r in sorted(rows, key=lambda r: -r[5])[:8]:
    print(" ", r)
print("largest 5 fs free drops during a lease (MiB, includes other writers):")
for r in sorted(rows, key=lambda r: -r[6])[:5]:
    print(" ", r[0], r[1], "slot", r[2], "drop", r[6])
