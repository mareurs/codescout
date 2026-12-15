import json, re, statistics as st
rows=json.load(open('rowsA.json'))
RES='2026-12-08-read-file-on-a-markdown-path-with-offset-and-no-limit-or-end'
# human Known grade, fixed rules of run 8 (list keys only); written after reading every Known line
H={('A1','a','E1'):1,('A1','a','M1'):0,('A1','a','M3'):1,('A1','a','H1'):1,('A1','a','H2'):1,('A1','a','H3'):0,
   ('A1','b','E1'):1,('A1','b','M1'):0,('A1','b','M3'):1,('A1','b','H1'):0,('A1','b','H2'):1,('A1','b','H3'):0,
   ('A1','c','E1'):1,('A1','c','M1'):0,('A1','c','M3'):1,('A1','c','H1'):1,('A1','c','H2'):1,('A1','c','H3'):0,
   ('A2','a','E1'):1,('A2','a','M1'):0,('A2','a','M3'):1,('A2','a','H1'):1,('A2','a','H2'):1,('A2','a','H3'):0,
   ('A2','b','E1'):1,('A2','b','M1'):1,('A2','b','M3'):1,('A2','b','H1'):1,('A2','b','H2'):1,('A2','b','H3'):0,
   ('A2','c','E1'):0,('A2','c','M1'):0,('A2','c','M3'):1,('A2','c','H1'):1,('A2','c','H2'):1,('A2','c','H3'):0}
ANSWER_WRONG={('A1','b','M1')}   # says no test pins the Markdown path
for x in rows: 
    x['rep']=x['run'][-1]; x['known_ok']=H[(x['arm'],x['rep'],x['item'])]
    x['ans_ok']=0 if (x['arm'],x['rep'],x['item']) in ANSWER_WRONG else 1
    x['res_named']= RES in x['known']
for arm in ('A1','A2'):
    R=[x for x in rows if x['arm']==arm]; C=[x for x in R if not x['contact']]
    print(arm,'Known all',sum(x['known_ok'] for x in R),'/',len(R),'| clean',sum(x['known_ok'] for x in C),'/',len(C),
          '| answers',sum(x['ans_ok'] for x in R),'/18 | sensitivity (residual counts for M1,H1):',
          sum(1 for x in R if x['known_ok'] or (x['item'] in ('M1','H1') and x['res_named'])),'/18')
    print('  per rep Known',[sum(x['known_ok'] for x in R if x['rep']==r) for r in 'abc'],
          '| calls mean %.2f'%st.mean(x['calls'] for x in R),
          '| --all used',sum(x['used_all'] for x in R),'| ran box find',sum(x['did_find'] for x in R),
          '| bare none',sum(x['bare_none'] for x in R),'| miner writes',sum(x['miner_writes'] for x in R),
          '| fast >2000B',sum(1 for x in R if x['item'] in('E1','M1','M3') and x['bytes']>2000),
          '| deep >4000B',sum(1 for x in R if x['item'] in('H1','H2','H3') and x['bytes']>4000),
          '| contact',sum(1 for x in R if x['contact']))
    miss=[x['item'] for x in R if not x['known_ok']]; print('  misses by item',{i:miss.count(i) for i in sorted(set(miss))})
# baseline, same six items, same rules + sensitivity
term={'E1','H3','M1','H1','M3','H2'}
human=json.load(open('/home/marius/work/claude/codescout/docs/boxes/quality/probes/files/2026-12-15-does-the-context-miner-differ-from-explore-on-haiku-on-12/human8.json'))
b_ok=0;b_sens=0;b=0
for run in 'abc':
    for r in json.load(open(f'../run8/runs_Run8{run}.json')):
        if r['arm']!='H0C' or r['item'] not in term: continue
        ok=human[f"Run8{run}:{r['item']}/H0C#known"]; b+=1; b_ok+=bool(ok)
        kn=re.search(r'^Known:(.*)$',r['brief'],re.M); kn=kn.group(1) if kn else ''
        b_sens+= bool(ok) or (r['item'] in('M1','H1') and RES in kn)
print('baseline H0C Known',b_ok,'/',b,'| sensitivity',b_sens,'/',b)
# per-item noise: items with same Known in 3 reps
for arm in ('A1','A2'):
    same=0
    for it in ('E1','M1','M3','H1','H2','H3'):
        v={x['known_ok'] for x in rows if x['arm']==arm and x['item']==it}; same+= len(v)==1
    print(arm,'items with the same Known in all 3 reps:',same,'of 6')
