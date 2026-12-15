import json, glob, os, re
base=os.path.expanduser('~/.claude-stef/projects/-home-marius-work-claude-codescout')
sc={x['id']:x for x in json.load(open('scenarios.json'))['items']}
CONTACT=['does-the-context-miner-differ','probes/files','human8','rows8','analysis8','scenarios.json','does-a-closed-entry-search']
rows=[]
for run in 'abc':
    for r in json.load(open(f'runs_RunA{run}.json')):
        p=glob.glob(base+'/**/'+r['agent'],recursive=True)[0]
        raw=open(p).read()
        cmds=[]
        for line in open(p):
            c=json.loads(line).get('message',{}).get('content')
            if isinstance(c,list):
                for b in c:
                    if b.get('type')=='tool_use' and b['name'].endswith('run_command'): cmds.append(b['input'].get('command',''))
        boxcmds=[c for c in cmds if 'codescout box' in c]
        used_all=any('--all' in c for c in boxcmds)
        did_find=any(' find ' in c for c in boxcmds)
        contact=[s for s in CONTACT if s in raw]
        m=re.search(r'^Known:(.*)$', r['brief'], re.M)
        known=(m.group(1).strip() if m else 'NO KNOWN LINE')
        ans=re.search(r'^Answer:(.*?)(?=^Evidence:)', r['brief'], re.M|re.S)
        ans=ans.group(1) if ans else r['brief']
        ok=all(re.search(rx, ans, re.I) for rx in sc[r['item']]['answer_all'])
        rows.append(dict(run='RunA'+run, arm=r['arm'], item=r['item'], calls=int(r['calls']), used_all=used_all, did_find=did_find,
            contact=contact, known=known, answer_screen=ok, bytes=len(r['brief'].encode()), bare_none=bool(re.fullmatch(r'none\.?', known.strip().lower())),
            miner_writes=int(r['miner_writes']), keys=sc[r['item']].get('known') or [], brief=r['brief']))
json.dump(rows,open('rowsA.json','w'),indent=1)
for x in rows:
    print(f"{x['run'][-1]} {x['arm']} {x['item']} calls={x['calls']:2d} all={int(x['used_all'])} find={int(x['did_find'])} contact={x['contact']} ans={int(x['answer_screen'])} B={x['bytes']}\n    K: {x['known'][:215]}")
