import random
random.seed(1)
def trial(off,on,items=20,reps=3,gate=0.15,perm=400):
    A=[[random.random()<on for _ in range(reps)] for _ in range(items)]
    B=[[random.random()<off for _ in range(reps)] for _ in range(items)]
    d=sum(sum(a)-sum(b) for a,b in zip(A,B))/(items*reps)
    if d<gate: return False
    ge=0
    for _ in range(perm):
        s=0
        for a,b in zip(A,B):
            x=a+b; random.shuffle(x); s+=sum(x[:reps])-sum(x[reps:])
        ge+= s/(items*reps)>=d-1e-9
    return (ge+1)/(perm+1)<0.05
for off,on in [(.3,.3),(.3,.5),(.3,.6),(.3,.7),(.5,.5),(.5,.7),(.5,.8)]:
    print(off,on,{(i,r,g): round(sum(trial(off,on,items=i,reps=r,gate=g) for _ in range(500))/500,2) for i,r,g in ((12,3,.2),(20,2,.15),(20,3,.15),(24,3,.15))})
