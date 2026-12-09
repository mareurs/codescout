import re, sys, tomllib, pathlib, subprocess
ADD = ["/dev/shm", "/tmp", "/home/marius/work"]
files = subprocess.run(["find", "/home/marius/work", "-maxdepth", "6", "-path", "*/.codescout/project.toml",
                        "-not", "-path", "*/.worktrees/*", "-not", "-path", "*/node_modules/*",
                        "-not", "-path", "*/target/*", "-not", "-path", "*archive*", "-not", "-path", "*eval-bins*", "-not", "-path", "*fixture*", "-not", "-path", "*_scratch*"],
                       capture_output=True, text=True).stdout.splitlines()
dry = "--dry" in sys.argv
def fmt(lst): return "[" + ", ".join('"%s"' % x for x in lst) + "]"
for f in sorted(files):
    p = pathlib.Path(f); s = p.read_text()
    try: cur = tomllib.loads(s)
    except Exception as e: print("SKIP unparseable", f, e); continue
    have = cur.get("security", {}).get("extra_write_roots", [])
    want = list(have) + [r for r in ADD if r not in have]
    if want == have: print("ok already", f); continue
    line = "extra_write_roots = " + fmt(want)
    m = re.search(r'^extra_write_roots\s*=\s*\[[^\]]*\]\s*$', s, re.M)
    if m: new = s[:m.start()] + line + s[m.end():]
    elif re.search(r'^\[security\]\s*$', s, re.M):
        h = re.search(r'^\[security\]\s*$', s, re.M); new = s[:h.end()] + "\n" + line + s[h.end():]
    else: new = s.rstrip("\n") + "\n\n[security]\n" + line + "\n"
    try:
        back = tomllib.loads(new)
        assert back["security"]["extra_write_roots"] == want
        # nothing else may change
        a = dict(cur); b = dict(back); a.get("security", {}).pop("extra_write_roots", None); b["security"].pop("extra_write_roots")
        assert a.get("security", {}) == b["security"] and {k: v for k, v in a.items() if k != "security"} == {k: v for k, v in b.items() if k != "security"}
    except Exception as e: print("SKIP verify failed", f, repr(e)); continue
    if not dry: p.write_text(new)
    print(("would edit" if dry else "edited"), f, "->", want)
