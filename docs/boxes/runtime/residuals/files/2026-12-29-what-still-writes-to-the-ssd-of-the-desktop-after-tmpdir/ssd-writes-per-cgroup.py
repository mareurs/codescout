# Bytes written to each NVMe disk per cgroup over a window, from io.stat, plus the device total and swap-out.
import glob,os,time,sys
W=int(sys.argv[1])
devs={open(f'/sys/block/{d}/dev').read().strip():d for d in os.listdir('/sys/block') if d.startswith('nvme')}
def cg():
    out={}
    for root,ds,fs in os.walk('/sys/fs/cgroup'):
        try: t=open(root+'/io.stat').read()
        except OSError: continue
        for l in t.splitlines():
            p=l.split()
            if p and p[0] in devs:
                kv=dict(x.split('=') for x in p[1:] if '=' in x)
                out[(devs[p[0]],root[14:] or '/')]=int(kv.get('wbytes',0))
    return out
def dev(): return {d:int(open(f'/sys/block/{d}/stat').read().split()[6])*512 for d in devs.values()}
def vm(): return {l.split()[0]:int(l.split()[1]) for l in open('/proc/vmstat')}
def zr(): return int(open('/sys/block/zram0/stat').read().split()[6])*512
a,da,va,za=cg(),dev(),vm(),zr(); time.sleep(W); b,db,vb,zb=cg(),dev(),vm(),zr()
M=1048576
for d in db: print(d,'total',(db[d]-da[d])//M,'MiB in',W,'s')
print('swap out total',(vb['pswpout']-va['pswpout'])*4//1024,'MiB, of it to zram0',(zb-za)//M,'MiB')
r=sorted(((b[k]-a.get(k,0),k) for k in b),reverse=True)
for n,(d,c) in r[:45]:
    if n>2*M: print(f'{n//M:7} MiB {d} {c[-150:]}')
