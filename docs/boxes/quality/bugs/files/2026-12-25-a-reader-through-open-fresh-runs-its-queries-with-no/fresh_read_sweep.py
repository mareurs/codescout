# Usage: python3 -I fresh_read_sweep.py <throwaway clone of this repository> <stop_at_lock.so> <codescout binary>...
#   gcc -shared -fPIC -O1 -o stop_at_lock.so stop_at_lock.c -ldl
# A read through `open_fresh` (`doc get` with its links) on an index that is current. The reader stops after its N-th
# lock call on derived.db-shm, for every N, and then after its N-th read of the file, for 30 N spread evenly; another process edits the title, adds a relation and refreshes the index;
# the reader goes on. Right answers: title and links both old, or both new.
import os, subprocess, sys, time, shutil, json, collections
R,SO=map(os.path.abspath,sys.argv[1:3]); BINS=list(map(os.path.abspath,sys.argv[3:]))
DB=f"{R}/.codescout/derived.db"; SAVE=f"{R}/.codescout/derived.save"; CNT=f"{R}/.codescout/locks"
ENV={k:v for k,v in os.environ.items() if not k.startswith(("CLAUDE","CODESCOUT"))}; ENV["RUST_LOG"]="error"
F="docs/boxes/knowledge/adr/2026-11-23-local-embed-is-opt-in-the-onnx-backends-stay-out-of-the.md"
KEY=os.path.basename(F)[:-3]; P=f"{R}/{F}"
READ=["call","doc",json.dumps({"action":"get","id":KEY,"include_links":True})]
def put(t): open(P,"w").write(t)
def fact(so): d=json.loads(so); return d["title"], json.dumps(d.get("links"),sort_keys=True)
def sweep(BIN,ON):
    def run(*a,**e): return subprocess.run([BIN,*a],cwd=R,env={**ENV,**e},capture_output=True,text=True)
    def index(): return run("call","doc",'{"action":"find","limit":1}')
    subprocess.run(["git","checkout","--",F],cwd=R,check=True)
    for x in ("","-wal","-shm"):
        if os.path.exists(DB+x): os.remove(DB+x)
    assert index().returncode==0
    T0=open(P).read(); old=[l for l in T0.splitlines() if l.startswith("title:")][0]
    T1=T0.replace(old,"title: RACED TITLE",1)+"\n**Rests on:** [[2026-11-23-contention-between-sessions-is-cut-at-the-artifact-one-file]]\n"
    a0=fact(run(*READ,LD_PRELOAD=SO,LOCK_COUNT=CNT,STOP_ON=ON).stdout); n=int(open(CNT).read()); shutil.copyfile(DB,SAVE)
    put(T1); a1=fact(run(*READ).stdout); assert a0[0]!=a1[0] and a0[1]!=a1[1],(a0,a1)
    res=collections.OrderedDict()
    for i in (range(1,n+1) if n<=45 else sorted({round(1+j*(n-1)/29) for j in range(30)})):
        put(T0)
        for x in ("-wal","-shm"):
            if os.path.exists(DB+x): os.remove(DB+x)
        shutil.copyfile(SAVE,DB)
        p=subprocess.Popen([BIN,*READ],cwd=R,env={**ENV,"LD_PRELOAD":SO,"STOP_AT":str(i),"STOP_ON":ON},stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
        while p.poll() is None and open(f"/proc/{p.pid}/stat").read().rsplit(")",1)[1].split()[0]!="T": time.sleep(0.005)
        k="not stopped "
        if p.poll() is None: put(T1); r=index(); k="" if r.returncode==0 else "refresh failed "; os.kill(p.pid,18)
        so,se=p.communicate()
        try: f=fact(so); k+="old" if f==a0 else "new" if f==a1 else f"WRONG title {'old' if f[0]==a0[0] else 'new'} links {'old' if f[1]==a0[1] else 'new' if f[1]==a1[1] else 'other'}"
        except Exception: k+="ERROR "+(so+se)[:200]
        res.setdefault(k,[]).append(i)
    print(os.path.basename(BIN),ON+"s",n,dict(res),flush=True)
    subprocess.run(["git","checkout","--",F],cwd=R,check=True)
for b in BINS:
    for on in os.environ.get("ON","lock read").split(): sweep(b,on)
os.remove(SAVE)
