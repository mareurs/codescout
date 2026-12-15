import importlib.util, json, os, subprocess, re
spec=importlib.util.spec_from_file_location('g6','scripts/evals/context-miner/grade_v6.py'); g=importlib.util.module_from_spec(spec); spec.loader.exec_module(g)
rows=json.load(open('/home/marius/.cache/cc-tmp/claude-1000/s/598802453864/scratchpad/runB/rowsB_graded.json'))
files=[x for x in subprocess.run(['git','ls-files'],capture_output=True,text=True).stdout.split('\n')+subprocess.run(['git','ls-files','--others','--exclude-standard'],capture_output=True,text=True).stdout.split('\n') if x]
for dp,dn,fn in os.walk('../claude-plugins/codescout-companion'):
    if '/.git' in dp or 'node_modules' in dp: continue
    files+= [os.path.join(dp,f) for f in fn]
files+=['/home/marius/.claude/CLAUDE.md','/home/marius/.claude-stef/CLAUDE.md']
alnum=lambda s: re.sub(r'[^a-z0-9]','',s.lower())
corpus={}; normc={}
for f in files:
    if f.startswith('.worktrees') or not os.path.isfile(f) or os.path.getsize(f)>3_000_000: continue
    try:
        corpus[f]=alnum(open(f,encoding='utf-8',errors='replace').read()); normc[f]=g.norm(g.read_lines(f))
    except Exception: pass
res={'arm':{}}
detail=[]
for x in rows:
    last=''
    for b in g.evidence_bullets(x['brief']):
        gr=g.grade_bullet(b,last); own=g.cite_source(b)
        if g.has_cite(own): last=(last+' '+g.inheritable(own)).strip()
        if gr not in('BAD','BAD_LINE'): continue
        bl=b.replace(os.getcwd()+'/',''); src=g.cite_source(bl)
        if last and g.BACKREF.search(src): src=src+' '+last
        segs=[]
        for q in g.QUOTE.findall(bl):
            for seg in g.ELLIPSIS.split(q.replace(g.ESC,'"')):
                s=g.norm([seg])
                if len(s)>=10: segs.append(s)
        union=' '.join(g.resolve(src)); whole=' '.join(g.resolve(src,whole=True))
        miss=[s for s in segs if s not in whole and s not in union]
        if gr=='BAD_LINE' or not miss: continue
        nf=[s for s in miss if not any(s in t for t in normc.values())]
        if not nf: continue  # class B, wrong cite, quote exists in another file
        cls=[]
        for s in nf:
            a=alnum(s)
            if any(a in t for t in corpus.values()): cls.append('C1 formatting only (found modulo punctuation/case)')
            else:
                h,t_=a[:25],a[-25:]
                both=any(h in t and t_ in t for t in corpus.values())
                cls.append('C2 words differ inside (start and end found in one file)' if both else 'C3 not in any file')
        k='C3' if any(c.startswith('C3') for c in cls) else ('C2' if any(c.startswith('C2') for c in cls) else 'C1')
        detail.append((x['run'][-1],x['arm'],x['item'],k,cls,bl.strip()[:300]))
from collections import Counter
print(Counter((d[1],d[3]) for d in detail))
with open('/home/marius/.cache/cc-tmp/claude-1000/s/598802453864/scratchpad/runB/bad_C_class.txt','w') as f:
    for d in detail: f.write(f"{d[0]} {d[1]} {d[2]} {d[3]} {d[4]}\n   {d[5]}\n")
