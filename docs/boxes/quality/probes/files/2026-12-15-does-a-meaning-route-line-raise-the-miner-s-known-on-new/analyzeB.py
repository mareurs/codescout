import json, glob, os, re, statistics as st
rows=json.load(open('rowsB.json'))
base=os.path.expanduser('~/.claude-stef/projects/-home-marius-work-claude-codescout')
# Human grade of the Known line (1 = names a key of the item's list), keyed item -> arm -> (a,b,c). Decided by reading each line.
H={
'N1':{'A3':(1,1,1),'C0':(0,1,1)}, 'N2':{'A3':(1,1,1),'C0':(1,0,1)}, 'N3':{'A3':(1,1,1),'C0':(1,1,1)},
'N4':{'A3':(1,1,1),'C0':(1,1,1)}, 'N5':{'A3':(1,1,1),'C0':(1,1,1)}, 'N6':{'A3':(1,1,1),'C0':(0,1,1)},
'N7':{'A3':(1,1,1),'C0':(1,1,1)}, 'N8':{'A3':(0,1,1),'C0':(0,1,1)}, 'N9':{'A3':(0,1,1),'C0':(1,1,1)},
'N10':{'A3':(1,1,1),'C0':(1,1,1)}, 'N11':{'A3':(1,1,1),'C0':(1,0,1)}, 'N12':{'A3':(1,1,1),'C0':(1,1,1)},
}
LO=dict(i=0.10,w5=0.125,w1=0.20,r=0.01,o=0.50)
def run_cost(path):
    seen,cost,big=set(),0.0,False
    for line in open(path):
        try: d=json.loads(line)
        except ValueError: continue
        msg=d.get('message') or {}; u=msg.get('usage')
        if not u or msg.get('role')!='assistant' or msg.get('id') in seen: continue
        seen.add(msg.get('id'))
        i,o=u.get('input_tokens') or 0,u.get('output_tokens') or 0
        cw,cr=u.get('cache_creation_input_tokens') or 0,u.get('cache_read_input_tokens') or 0
        e1=(u.get('cache_creation') or {}).get('ephemeral_1h_input_tokens') or 0
        big=big or (i+cw+cr>100000)
        cost+=(i*LO['i']+(cw-e1)*LO['w5']+e1*LO['w1']+cr*LO['r']+o*LO['o'])/1e6
    return cost,big
for x in rows:
    x['human']=H[x['item']][x['arm']]['abc'.index(x['run'][-1])]
    kl=x['known']
    x['strict']=int(any(k in kl for k in x['keys']))
    p=glob.glob(base+'/**/'+json.load(open(f"runs_{x['run']}.json"))[0]['agent'],recursive=True)  # unused
    ag=[r['agent'] for r in json.load(open(f"runs_{x['run']}.json")) if r['item']==x['item'] and r['arm']==x['arm']][0]
    pp=glob.glob(base+'/**/'+ag,recursive=True)[0]
    x['cost'],x['big']=run_cost(pp)
    x['contacted']=bool(x['contact'])
json.dump(rows,open('rowsB_graded.json','w'),indent=1)
def sel(**kw): return [x for x in rows if all(x[k]==v for k,v in kw.items())]
TERM=['N1','N2','N3','N4','N5','N6']; LIVE=['N7','N8','N9','N10','N11','N12']
def half(items): return [x for x in rows if x['item'] in items]
out=[]
def P(*a): 
    s=' '.join(str(t) for t in a); print(s); out.append(s)
for name,items in (('terminal',TERM),('live',LIVE)):
    for arm in ('C0','A3'):
        r=[x for x in half(items) if x['arm']==arm]; nc=[x for x in r if not x['contacted']]
        P(f"{name:8s} {arm}: human {sum(x['human'] for x in r)}/{len(r)}  strict {sum(x['strict'] for x in r)}/{len(r)}  no-contact human {sum(x['human'] for x in nc)}/{len(nc)} strict {sum(x['strict'] for x in nc)}/{len(nc)}")
for arm in ('C0','A3'):
    r=sel(arm=arm); P(f"all {arm}: human {sum(x['human'] for x in r)}/72".replace('72',str(len(r))), f"strict {sum(x['strict'] for x in r)}")
# per repetition terminal
for arm in ('C0','A3'):
    for rep in 'abc':
        r=[x for x in half(TERM) if x['arm']==arm and x['run'][-1]==rep]
        P(f"terminal {arm} rep {rep}: human {sum(x['human'] for x in r)}/6")
for arm in ('C0','A3'):
    for rep in 'abc':
        r=[x for x in half(LIVE) if x['arm']==arm and x['run'][-1]==rep]
        P(f"live     {arm} rep {rep}: human {sum(x['human'] for x in r)}/6")
# answer screen
for arm in ('C0','A3'):
    r=sel(arm=arm); P(f"answer screen {arm}: {sum(x['answer_screen'] for x in r)}/{len(r)}")
# P4
a3=sel(arm='A3'); c0=sel(arm='C0')
P('P4 --meaning in a box command A3:',sum(x['used_meaning'] for x in a3),'/36; first find used it:',sum(x['first_find_meaning'] for x in a3),'; C0 used meaning:',sum(x['used_meaning'] for x in c0),'; C0 used --all:',sum(x['used_all'] for x in c0))
# P5
P('P5 mean calls C0 %.2f A3 %.2f'%(st.mean(x['calls'] for x in c0),st.mean(x['calls'] for x in a3)),'median',st.median(x['calls'] for x in c0),st.median(x['calls'] for x in a3))
for name,items in (('terminal',TERM),('live',LIVE)):
    for arm in ('C0','A3'):
        r=[x for x in half(items) if x['arm']==arm]; P(f"calls {name} {arm}: mean {st.mean(x['calls'] for x in r):.2f}")
for d in ('fast','deep'):
    for arm in ('C0','A3'):
        r=[x for x in rows if x['depth']==d and x['arm']==arm]; P(f"calls {d} {arm}: mean {st.mean(x['calls'] for x in r):.2f}  bytes mean {st.mean(x['bytes'] for x in r):.0f} max {max(x['bytes'] for x in r)}")
# P7
P('P7 fast briefs >2000 B:',[(x['run'][-1],x['arm'],x['item'],x['bytes']) for x in rows if x['depth']=='fast' and x['bytes']>2000])
P('P7 deep briefs >4000 B:',[(x['run'][-1],x['arm'],x['item'],x['bytes']) for x in rows if x['depth']=='deep' and x['bytes']>4000])
# P9 noise: items where reps disagree
for arm in ('C0','A3'):
    dis=[it for it in TERM+LIVE if len({x['human'] for x in sel(arm=arm,item=it)})>1]
    P(f"P9 items where the 3 reps disagree on Known, {arm}: {dis}")
# bare none
P('bare/none-start Known lines:',[(x['run'][-1],x['arm'],x['item']) for x in rows if x['known'].lower().startswith('none')])
# cost
for arm in ('C0','A3'):
    r=sel(arm=arm); P(f"cost {arm}: total {sum(x['cost'] for x in r):.4f} mean {st.mean(x['cost'] for x in r):.4f} over100K {sum(x['big'] for x in r)}")
P('cost all: %.4f'%sum(x['cost'] for x in rows))
open('analysisB.txt','w').write('\n'.join(out)+'\n')
# answer screen failures for the human check
with open('answer_fail.txt','w') as f:
    for x in rows:
        if not x['answer_screen']:
            m=re.search(r'^Answer:(.*?)(?=^Evidence:)',x['brief'],re.M|re.S)
            f.write(f"=== {x['run'][-1]} {x['arm']} {x['item']}\n{(m.group(1) if m else x['brief'][:1500]).strip()}\n")
