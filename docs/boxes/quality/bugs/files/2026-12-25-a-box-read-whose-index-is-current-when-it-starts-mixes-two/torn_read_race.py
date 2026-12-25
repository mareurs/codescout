# Usage: python3 -I torn_read_race.py <throwaway clone of this repository> <codescout binary> <runs> <longest delay in s>
# The index is current at the start; the reader is paused, another process edits and refreshes, the reader goes on.
# Right answers: the whole old one or the whole new one.
import os, subprocess, sys, time, random, shutil
R,BIN=map(os.path.abspath,sys.argv[1:3]); N=int(sys.argv[3]); WR=BIN
DB=f"{R}/.codescout/derived.db"; SAVE=f"{R}/.codescout/derived.save"
ENV={k:v for k,v in os.environ.items() if not k.startswith(("CLAUDE","CODESCOUT"))}; ENV["RUST_LOG"]="error"
F="docs/boxes/knowledge/adr/2026-11-23-local-embed-is-opt-in-the-onnx-backends-stay-out-of-the.md"
KEY=os.path.basename(F)[:-3]; P=f"{R}/{F}"
def run(b,*a): return subprocess.run([b,*a],cwd=R,env=ENV,capture_output=True,text=True)
def index(): return run(WR,"call","doc",'{"action":"find","limit":1}')
READ=["box","knowledge/adr","graph",KEY,"--json"]
subprocess.run(["git","checkout","--",F],cwd=R,check=True); assert index().returncode==0
T0=open(P).read(); old=[l for l in T0.splitlines() if l.startswith("title:")][0]
T1=T0.replace(old,"title: RACED TITLE",1)+"\n**Rests on:** [[2026-11-23-contention-between-sessions-is-cut-at-the-artifact-one-file]]\n"
shutil.copyfile(DB,SAVE); a0=run(BIN,*READ).stdout
open(P,"w").write(T1); a1=run(BIN,*READ).stdout; assert a0!=a1
res={"old":0,"new":0,"WRONG":0}; when=[]; paused=0
random.seed(2)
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
    k="old" if so==a0 else "new" if so==a1 else "WRONG"; res[k]+=1
    if k=="WRONG":
        when.append(round(d,2))
print("runs",N,"paused",paused,res,sorted(when),flush=True)
subprocess.run(["git","checkout","--",F],cwd=R,check=True); index(); os.remove(SAVE)
