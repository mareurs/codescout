import json,sys,importlib.util,collections
def load(n,p):
    s=importlib.util.spec_from_file_location(n,p);m=importlib.util.module_from_spec(s);s.loader.exec_module(m);return m
g5=load("g5","scripts/evals/context-miner/grade.py"); g6=load("g6","scripts/evals/context-miner/grade_v6.py")
D="docs/boxes/quality/probes/files/2026-12-14-does-the-context-miner-differ-from-explore-on-haiku-on-12/"
tot=collections.defaultdict(collections.Counter); moved=collections.Counter(); ex=[]
for lab in "abc":
    for r in json.load(open(D+"runs_Run7%s_all.json"%lab)):
        a=g5.grade(r)["grades"]; b=g6.grade(r)["grades"]
        for x,y,bl in zip(a,b,g5.evidence_bullets(r["brief"])):
            tot[r["arm"]][("v5",x)]+=1; tot[r["arm"]][("v6",y)]+=1
            if x!=y: moved[(x,y)]+=1; ex.append((r["item"],r["arm"],x,y,bl[:150]))
for arm in tot:
    print(arm,{k[0]+":"+k[1]:v for k,v in sorted(tot[arm].items())})
print("moved",dict(moved))
for e in ex: print(e)
