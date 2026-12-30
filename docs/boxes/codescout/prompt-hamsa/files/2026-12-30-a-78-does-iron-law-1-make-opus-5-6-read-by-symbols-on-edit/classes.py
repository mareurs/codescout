import pathlib,re,collections as C,statistics as st,json,sys
import loss
def run(d):
    cs=loss.calls(d); turns=[]
    for c in cs:
        if not turns or turns[-1][0]!=c['mid']: turns.append((c['mid'],[]))
        turns[-1][1].append(c)
    pend=C.defaultdict(set); k=C.Counter(); by=C.Counter(); struct=False
    for _,cc in turns:
        tags=[]
        for c in cc:
            n,a,r=c['n'],c['a'],loss.INJ.sub('',c['r']); t='work'
            f=str(a.get('path','')).split('/')[-1]
            if c['err']: t='F edit call that is not JSON'
            elif n=='ToolSearch': t='H load tools (harness)'
            elif n=='search_by_description' and '"total": 0' in r: t='H search with no index (fixture)'
            elif n=='symbols' and a.get('include_body') and len(r)<1000: t='A type body without its methods'
            elif n=='read_file' and f in loss.FIX:
                s=int(a.get('start_line') or 1); q=min(int(a.get('end_line') or 9**9),len(loss.FIX[f])); m=re.search(r'\[(\d+) of \d+ lines shown\]',r); sh=int(m[1]) if m else q-s+1
                got=set(range(s,s+sh)); 
                if got&pend[f] and len(got&pend[f])>=.5*len(got): t='B second read for the cut part'
                pend[f]-=got
                if m and s+sh<=q: pend[f]|=set(range(s+sh,q+1)); k['B a read is cut']+=1
            elif n=='run_command' and re.search(r'git (diff|status)',str(a.get('command'))): t='G git diff after the edit'
            tags.append(t); k[t]+=1; by[t]+=len(r)
        if all(x!='work' for x in tags): k['TURN only '+'+'.join(sorted({x[0] for x in tags}))]+=1
    k['turns']=len(turns)
    return k,by
R=[(d.name.split('-')[0],d.name.split('-')[1],*run(d)) for d in sorted(pathlib.Path('runs/a78').iterdir())]
keys=sorted({x for r in R for x in r[2]})
print(f"{'':38}"+''.join(f'{t:>7}' for t in('e1','e2','e6','e8'))+'   | law runs  nolaw runs  | kB')
for x in keys:
    print(f'{x:38}'+''.join(f"{sum(r[2][x]>0 for r in R if r[1]==t):>4}/18" for t in('e1','e2','e6','e8'))+f"   | {sum(r[2][x]>0 for r in R if r[0]=='law'):>3}/36   {sum(r[2][x]>0 for r in R if r[0]=='nolaw'):>3}/36   | {sum(r[3][x] for r in R)/1000:.1f}  total {sum(r[2][x] for r in R)}")
# what the source outside the changed items is
for t in('e1','e2','e6','e8'):
    o=C.Counter()
    for d in pathlib.Path('runs/a78').iterdir():
        if d.name.split('-')[1]!=t: continue
        need=loss.touched((d/'diff.patch').read_text()); nl={(f,i) for f,s,e,*_ in need for i in range(s,e+1)}
        for c in loss.calls(d):
            f=str(c['a'].get('path','')).split('/')[-1]
            if c['n']!='read_file' or f not in loss.FIX: continue
            s=int(c['a'].get('start_line') or 1); q=min(int(c['a'].get('end_line') or 9**9),len(loss.FIX[f])); m=re.search(r'\[(\d+) of \d+ lines shown\]',c['r']); q=s+int(m[1])-1 if m else q
            for i in range(s,q+1):
                if (f,i) not in nl:
                    e=loss.enc(f,i); o[(f[:-3],e[2] if e else '-')]+=len(loss.FIX[f][i-1])+1
    print(t,[(k[0]+':'+k[1],round(v/18000,2)) for k,v in o.most_common(9)])
# grep breadth
for t in('e1','e2','e6','e8'):
    g=[(len(loss.INJ.sub('',c['r'])),c['a'].get('pattern')) for d in pathlib.Path('runs/a78').iterdir() if d.name.split('-')[1]==t for c in loss.calls(d) if c['n']=='grep']
    print(t,'grep calls per run',round(len(g)/18,1),'median bytes',st.median(x[0] for x in g),'largest',sorted(g,reverse=True)[:2])
