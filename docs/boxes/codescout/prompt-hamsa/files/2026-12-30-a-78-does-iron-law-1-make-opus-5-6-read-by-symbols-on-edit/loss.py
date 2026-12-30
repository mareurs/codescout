"""Where do the bytes that an agent gets go? Classifies every tool result of the saved runs."""
import json,pathlib,re,collections as C,statistics as st,sys
FIX={p.name:p.read_text().split('\n') for p in pathlib.Path('fixture/src').glob('*.rs')}
ITEM=re.compile(r'^(\s*)(?:pub(?:\([a-z]+\))? )?(?:async )?(?:unsafe )?(fn|struct|enum|trait|const|static|type|macro_rules!)\b\s*(\w+)?')
def items(L):
    out=[]; 
    for i,l in enumerate(L):
        m=ITEM.match(l)
        if not m or len(m[1])>4: continue
        e=i
        if not l.rstrip().endswith(';'):
            while e<len(L)-1 and not (L[e].startswith(m[1]+'}') or (e>i and L[e].startswith(m[1]+']')) or (L[e].rstrip().endswith(';') and L[e].startswith(m[1]) and not L[e].startswith(m[1]+' ') and e>i)): 
                if L[e].rstrip().endswith('}') and e==i: break
                e+=1
        s=i
        while s>0 and re.match(r'\s*(///|#\[|//)',L[s-1]): s-=1
        out.append((s+1,e+1,m[3] or m[2],m[2]))
    return out
IT={f:items(L) for f,L in FIX.items()}
def enc(f,n):
    c=[x for x in IT[f] if x[0]<=n<=x[1]]
    return min(c,key=lambda x:x[1]-x[0]) if c else None
def touched(patch):
    need=set(); f=None
    for l in patch.split('\n'):
        if l.startswith('--- a/'): f=l[6:].split('/')[-1]
        elif l.startswith('@@'): old=int(re.match(r'@@ -(\d+)',l)[1])
        elif f in FIX and l and l[0] in '+- ' and not l.startswith('+++'):
            if l[0]=='+': 
                for n in(old-1,old):
                    x=enc(f,n)
                    if x: need.add((f,)+x)
            else:
                if l[0]=='-':
                    x=enc(f,old)
                    if x: need.add((f,)+x)
                old+=1
    return need
def calls(d):
    c={};o=[]
    for l in open(d/'stream.jsonl'):
        m=json.loads(l)
        if m.get('type')=='assistant':
            mid=m['message'].get('id')
            for b in m['message']['content']:
                if b.get('type')=='tool_use': c[b['id']]=dict(n=b['name'].split('__')[-1],a=b['input'],r='',mid=mid,err=False); o.append(b['id'])
        elif m.get('type')=='user' and isinstance(m['message']['content'],list):
            for b in m['message']['content']:
                if b.get('type')=='tool_result' and b['tool_use_id'] in c:
                    x=b['content']; c[b['tool_use_id']]['r']=x if isinstance(x,str) else ''.join(y.get('text','') for y in x); c[b['tool_use_id']]['err']=bool(b.get('is_error'))
    return [c[i] for i in o]
INJ=re.compile(r'<!-- (?:auto-injected).*?<!-- end auto-injected.*?-->',re.S)
STATUS=re.compile(r"(?:\[codescout\] paths are relative|## Project Status \(details\)).*",re.S)
def analyse(d):
    r=C.Counter(); ev=[]; seen=C.defaultdict(set); need=touched((d/'diff.patch').read_text()) if (d/'diff.patch').exists() else set(); pend=C.defaultdict(set)
    nl=C.defaultdict(set)
    for f,s,e,*_ in need: nl[f]|=set(range(s,e+1))
    cs=calls(d)
    for c in cs:
        t=c['r']; inj=sum(len(x) for x in INJ.findall(t)); t2=INJ.sub('',t); m=STATUS.search(t2); sta=len(m[0]) if m else 0; t2=t2[:m.start()] if m else t2
        r['guide text added to answers']+=inj; r['project status added to answers']+=sta; body=len(t2); n=c['n']
        if c['err']: ev.append(('error',n,t[:160]))
        if n=='search_by_description': r['empty search (no index)' if '"total": 0' in t else 'search']+=body
        elif n=='read_file' and str(c['a'].get('path','')).split('/')[-1] in FIX and 'start_line' in str(c['a'])+'start_line':
            f=c['a']['path'].split('/')[-1]; s=int(c['a'].get('start_line') or 1); q=int(c['a'].get('end_line') or len(FIX[f])); q=min(q,len(FIX[f]))
            k=re.search(r'\[(\d+) of \d+ lines shown\]',t2); shown=int(k[1]) if k else q-s+1
            got=set(range(s,s+shown)); size=lambda S:sum(len(FIX[f][i-1])+1 for i in S if i<=len(FIX[f]))
            again=got&seen[f]; new=got-again
            if '.worktrees' in c['a']['path'] or True:
                r['source seen again']+=size(again); r['source, new, in an item that the patch changes']+=size(new&nl[f]); r['source, new, other']+=size(new-nl[f])
            if new and new<=pend[f]: ev.append(('call only to get the cut rest',f,(s,q)))
            elif got&pend[f]: ev.append(('call overlaps a cut rest',f,(s,q)))
            if k and s+shown<=q: pend[f]|=set(range(s+shown,q+1)); ev.append(('read cut by the limit',f,(s,q,shown)))
            if len(again)>.8*len(got): ev.append(('read of lines seen before',f,(s,q)))
            seen[f]|=got; pend[f]-=got
        elif n=='symbols':
            if c['a'].get('include_body'): 
                r['symbols body']+=body
                L=[(f,int(a),int(b)) for f,a,b in re.findall(r'(\w+\.rs)[^\n]*?L(\d+)-(\d+)',t2)]
                for f,a,b in L:
                    if f in FIX and str(c['a'].get('name')) in FIX[f][min(a+0,len(FIX[f]))-1:b] .__str__(): pass
                ev.append(('symbols body',c['a'].get('name'),body))
            else: r['symbols overview']+=body
        elif n=='grep': r['grep']+=body
        elif n in('edit_file','edit_code','create_file'): r['edit answers']+=body
        elif n=='run_command':
            cmd=c['a'].get('command','')
            r['git diff / status after the edit' if re.search(r'git (diff|status)',cmd) and not re.search(r'sed -n',cmd) else 'shell read or search']+=body
        elif n=='ToolSearch': pass
        else: r['other tools']+=body
    return r,ev,need,cs
if __name__=='__main__':
    tag,tasks=sys.argv[1],sys.argv[2].split(',')
    for t in tasks:
        ds=[d for d in sorted(pathlib.Path('runs/'+tag).iterdir()) if d.name.split('-')[1]==t]
        R=[analyse(d) for d in ds]; tot=C.Counter()
        for r,*_ in R: tot+=r
        S=sum(tot.values()); print(f'\n=== {tag} {t}  runs {len(ds)}  kB per run {S/len(ds)/1000:.1f}  calls {st.mean(len(x[3]) for x in R):.1f}  model turns {st.mean(len({c["mid"] for c in x[3]}) for x in R):.1f}')
        for k,v in tot.most_common(): print(f'   {v/len(ds)/1000:6.2f} kB {100*v/S:5.1f}%  {k}')
        e=C.Counter(); er=C.defaultdict(set)
        for i,(r,ev,_,_) in enumerate(R):
            for x in ev: e[x[0]]+=1; er[x[0]].add(i)
        for k,v in e.most_common(): print(f'      event {k}: {v} in {len(er[k])} of {len(ds)} runs')
        for x in [x for r in R for x in r[1] if x[0]=='error'][:4]: print('      ',x)
        print('      changed items:',C.Counter(n[3] for r in R for n in r[2]).most_common(9))
