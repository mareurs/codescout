import json, glob, os, re
base=os.path.expanduser('~/.claude-stef/projects/-home-marius-work-claude-codescout')
sc={x['id']:x for x in json.load(open('scenarios.json'))['items']}
CONTACT=['does-the-context-miner-differ','does-a-closed-entry-search','does-a-meaning','probes/files','human8','rows8','rowsA','analysis8','analysisA','scenarios.json']
rows=[]
for run in 'abc':
    for r in json.load(open(f'runs_RunB{run}.json')):
        p=glob.glob(base+'/**/'+r['agent'],recursive=True)[0]
        raw=open(p).read()
        cmds=[]
        for line in open(p):
            c=json.loads(line).get('message',{}).get('content')
            if isinstance(c,list):
                for b in c:
                    if b.get('type')=='tool_use' and b['name'].endswith('run_command'): cmds.append(b['input'].get('command',''))
        boxcmds=[c for c in cmds if 'codescout box' in c]
        finds=[c for c in boxcmds if ' find ' in c]
        used_all=any('--all' in c for c in boxcmds)
        used_meaning=any('--meaning' in c for c in boxcmds)
        first_find_meaning=bool(finds) and '--meaning' in finds[0]
        contact=[s for s in CONTACT if s in raw]
        m=re.search(r'^Known:(.*)$', r['brief'], re.M)
        known=(m.group(1).strip() if m else 'NO KNOWN LINE')
        ans=re.search(r'^Answer:(.*?)(?=^Evidence:)', r['brief'], re.M|re.S)
        ans=ans.group(1) if ans else r['brief']
        ok=all(re.search(rx, ans, re.I) for rx in sc[r['item']]['answer_all'])
        keys=sc[r['item']].get('known') or []
        keyhit=[k for k in keys if k in r['brief'].split('Known:')[-1]] if 'Known:' in r['brief'] else []
        rows.append(dict(run='RunB'+run, arm=r['arm'], item=r['item'], depth=sc[r['item']]['depth'], tier=sc[r['item']]['tier'],
            calls=int(r['calls']), valid=r['valid'], model=r['model'], used_all=used_all, used_meaning=used_meaning, first_find_meaning=first_find_meaning,
            did_find=bool(finds), contact=contact, known=known, answer_screen=ok, bytes=len(r['brief'].encode()),
            bare_none=bool(re.fullmatch(r'none\.?', known.strip().lower())), miner_writes=int(r['miner_writes']), recon_writes=int(r['recon_writes']),
            tokens=r['tokens'], keys=keys, keyhit=keyhit, brief=r['brief']))
json.dump(rows,open('rowsB.json','w'),indent=1)
print(len(rows))
from collections import Counter
print('models',Counter(x['model'] for x in rows)); print('valid',Counter(str(x['valid']) for x in rows))
print('miner_writes',sum(x['miner_writes'] for x in rows),'recon_writes',sum(x['recon_writes'] for x in rows))
