#!/usr/bin/env python3
"""crop_ends.py FILES...: split fallen field crop by what happened to each crop (#464)."""
import sys, re, collections as C
kv = lambda s: dict(re.findall(r'(\w+)=(-?\d+)', s))
fell=[]; ins=[]; gone=0; store_fallen=0; store_in=0
for f in sys.argv[1:]:
    for line in open(f, errors='replace'):
        if line.startswith('CROP FELL'):
            p=line.split(); d=kv(line); d={k:int(v) for k,v in d.items()}; d['day']=int(p[2][1:]); d['what']=p[3]; d['file']=f; fell.append(d)
        elif line.startswith('CROP IN'):
            p=line.split(); d={k:int(v) for k,v in kv(line).items()}; d['day']=int(p[2][1:]); d['what']=p[3]; ins.append(d)
        elif line.startswith('CROP GONE'): gone+=1
        elif line.startswith('STORE field_crop_fallen '): last_f=int(line.split()[2])
        elif line.startswith('STORE field_crop_brought_in '): last_i=int(line.split()[2])
    store_fallen+=last_f; store_in+=last_i
print(f"crops brought in {len(ins)}, crops that fell {len(fell)}, gone lines {gone}")
print(f"STORE fallen {store_fallen}, brought in {store_in}")
tot=sum(d['standing'] for d in fell); print(f"standing at season end, summed {tot}")
plant=takeable=0
for d in fell:
    h=d['stand']*3//4; pl=d['stand']-h
    tk=max(0,min(h-d['taken'], d['standing']-pl)); d['takeable']=tk
    plant+=d['standing']-tk; takeable+=tk
print(f"  of which the plant (never pickable) {plant}, pickable left {takeable}")
def split(name, key):
    g=C.defaultdict(lambda:[0,0,0])
    for d in fell:
        k=key(d); g[k][0]+=1; g[k][1]+=d['standing']; g[k][2]+=d['takeable']
    print(name)
    for k in sorted(g): print(f"   {str(k):28} crops {g[k][0]:6} standing {g[k][1]:9} pickable {g[k][2]:9}")
split("by how much was picked", lambda d: 'none picked' if d['taken']==0 else ('under half the harvest' if d['taken']*2 < d['stand']*3//4 else 'half the harvest or more'))
split("by days it stood ripe", lambda d: 'never ripe?' if d['ripe_on']<0 else min(d['day']-d['ripe_on'],99)//7*7)
split("by band (0 within a walk)", lambda d: d['band'])
split("by people living within a walk", lambda d: min(d['near'],10))
split("by crop", lambda d: d['what'])
split("by workers on it", lambda d: min(d['workers'],5))
dd=C.Counter(min(d['day']-d['ripe_on'],99)//7*7 for d in ins if d['ripe_on']>=0)
print("brought in, days from ripe to in:", sorted(dd.items()))
