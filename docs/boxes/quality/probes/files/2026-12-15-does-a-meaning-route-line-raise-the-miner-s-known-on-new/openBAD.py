import importlib.util, json, os, subprocess, re, sys
spec=importlib.util.spec_from_file_location('g6','scripts/evals/context-miner/grade_v6.py'); g=importlib.util.module_from_spec(spec); spec.loader.exec_module(g)
rows=json.load(open('/home/marius/.cache/cc-tmp/claude-1000/s/598802453864/scratchpad/runB/rowsB_graded.json'))
files=subprocess.run(['git','ls-files'],capture_output=True,text=True).stdout.split('\n')
files+=subprocess.run(['git','ls-files','--others','--exclude-standard'],capture_output=True,text=True).stdout.split('\n')
extra=[]
for root in ('../claude-plugins/codescout-companion',):
    for dp,dn,fn in os.walk(root):
        if '/.git' in dp or 'node_modules' in dp: continue
        for f in fn: extra.append(os.path.join(dp,f))
corpus={}
for f in [x for x in files if x]+extra:
    if f.startswith('.worktrees') or not os.path.isfile(f) or os.path.getsize(f)>3_000_000: continue
    try: corpus[f]=g.norm(g.read_lines(f))
    except Exception: pass
for p in ('/home/marius/.claude/CLAUDE.md','/home/marius/.claude-stef/CLAUDE.md'):
    if os.path.isfile(p): corpus[p]=g.norm(g.read_lines(p))
out=[]; cls={}
for x in rows:
    bullets=g.evidence_bullets(x['brief']); last=''
    for b in bullets:
        gr=g.grade_bullet(b,last)
        own=g.cite_source(b)
        if g.has_cite(own): last=(last+' '+g.inheritable(own)).strip()
        if gr not in ('BAD','BAD_LINE'): continue
        bl=b.replace(os.getcwd()+'/','')
        src=g.cite_source(bl)
        if last and g.BACKREF.search(src): src=src+' '+last
        segs=[]
        for q in g.QUOTE.findall(bl):
            for seg in g.ELLIPSIS.split(q.replace(g.ESC,'"')):
                seg=g.norm([seg])
                if len(seg)>=10: segs.append(seg)
        union=' '.join(g.resolve(src)); whole=' '.join(g.resolve(src,whole=True))
        miss=[s for s in segs if s not in union]
        if gr=='BAD_LINE': c='A wrong-line (quote is in the cited file)'
        else:
            nf=[s for s in miss if s not in whole]
            elsewhere=[s for s in nf if any(s in t for t in corpus.values())]
            if len(elsewhere)==len(nf): c='B wrong-cite (quote exists in another file)'
            else: c='C quote in no file'
        key=(x['arm'],c[0]); cls[key]=cls.get(key,0)+1
        out.append((x['run'][-1],x['arm'],x['item'],c,bl.strip()[:420],[s[:90] for s in miss if s not in whole and not any(s in t for t in corpus.values())]))
for k in sorted(cls): print(k,cls[k])
with open('/home/marius/.cache/cc-tmp/claude-1000/s/598802453864/scratchpad/runB/bad_open.txt','w') as f:
    for o in out: f.write(f"--- {o[0]} {o[1]} {o[2]} {o[3]}\n{o[4]}\n   NOT IN ANY FILE: {o[5]}\n")
print(len(out),'BAD bullets opened')
