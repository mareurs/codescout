# Usage: python3 -I fresh_read_race.py <throwaway clone of this repository> <codescout binary> <runs> <longest delay in s>
# A read through `open_fresh` (`doc get` with its links) on an index that is current. The reader is paused, another
# process edits the title and adds a relation and refreshes, the reader goes on.
# Right answers: title and links both old, or both new. `call` of a `find` refreshes the index.
import os, subprocess, sys, time, random, shutil, json, collections
R,BIN=map(os.path.abspath,sys.argv[1:3]); N=int(sys.argv[3])
DB=f"{R}/.codescout/derived.db"; SAVE=f"{R}/.codescout/derived.save"
ENV={k:v for k,v in os.environ.items() if not k.startswith(("CLAUDE","CODESCOUT"))}; ENV["RUST_LOG"]="error"
F="docs/boxes/knowledge/adr/2026-11-23-local-embed-is-opt-in-the-onnx-backends-stay-out-of-the.md"
KEY=os.path.basename(F)[:-3]; P=f"{R}/{F}"
def run(*a): return subprocess.run([BIN,*a],cwd=R,env=ENV,capture_output=True,text=True)
def index(): return run("call","doc",'{"action":"find","limit":1}')
READ=["call","doc",json.dumps({"action":"get","id":KEY,"include_links":True})]
def fact(so):
    d=json.loads(so); return d["title"], json.dumps(d.get("links"),sort_keys=True)
subprocess.run(["git","checkout","--",F],cwd=R,check=True); assert index().returncode==0
T0=open(P).read(); old=[l for l in T0.splitlines() if l.startswith("title:")][0]
T1=T0.replace(old,"title: RACED TITLE",1)+"\n**Rests on:** [[2026-11-23-contention-between-sessions-is-cut-at-the-artifact-one-file]]\n"
shutil.copyfile(DB,SAVE); a0=fact(run(*READ).stdout)
open(P,"w").write(T1); a1=fact(run(*READ).stdout); assert a0[0]!=a1[0] and a0[1]!=a1[1],(a0,a1)
res=collections.Counter(); when=[]; paused=0; example=None; random.seed(2)
for i in range(N):
    open(P,"w").write(T0)
    for x in ("-wal","-shm"):
        try: os.remove(DB+x)
        except FileNotFoundError: pass
    shutil.copyfile(SAVE,DB)
    p=subprocess.Popen([BIN,*READ],cwd=R,env=ENV,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
    d=random.uniform(0.02,float(sys.argv[4])); time.sleep(d)
    if p.poll() is None:
        paused+=1; os.kill(p.pid,19); open(P,"w").write(T1); index(); os.kill(p.pid,18)
    so,se=p.communicate()
    try: f=fact(so)
    except Exception: res["ERROR"]+=1; example=example or (so+se)[:300]; continue
    k="old" if f==a0 else "new" if f==a1 else "WRONG"; res[k]+=1
    if k=="WRONG": when.append(round(d,3)); example=example or (f[0],"links new" if f[1]==a1[1] else "links old" if f[1]==a0[1] else "links other")
print("runs",N,"paused",paused,dict(res),sorted(when),example,flush=True)
subprocess.run(["git","checkout","--",F],cwd=R,check=True); index(); os.remove(SAVE)
