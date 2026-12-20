"""Sort field crop fallen beyond a walk by where it came from (#467).

    python3 tools/measure/far_fallen_sources.py RUN_DIR

Reads the FART lines of trace_fallen_crop.py. For each band past a walk
(1: one to two walks from the nearest home, 2: farther) it splits what fell
into crop sown this season and crop that grew back unsown, by how far the
last sower's hearth was from the field when they sowed it, and whether a
camp moved since.
"""
import sys, glob, collections
D=sys.argv[1]; W=12
tot=collections.Counter(); c=collections.Counter(); per_world=collections.defaultdict(collections.Counter)
def dist(x):
    if x==-1: return "no hearth"
    if x in (-2,-3): return "dead"
    return "<=12" if x<=W else "13-24" if x<=2*W else ">24"
for f in sorted(glob.glob(D+"/s[mc]_s*.txt")):
    wn=f.split('/')[-1]
    for l in open(f, errors="replace"):
        if not l.startswith("FART"): continue
        t=l.split(); day=int(t[1][1:]); band=int(t[3]); amt=int(t[5])
        workers=[int(x) for x in t[7].strip("[]").split(",") if x]
        tot[band]+=amt
        if band==0: continue
        kv=dict(zip(t[8::2],t[9::2]))
        B="band%d"%band
        if kv.get("how")=="none":
            c[(B,"no origin")]+=amt; continue
        sthen=int(kv["sower_then"]); snow=int(kv["sower_now"]); sown=int(kv["sown_day"]); moved=int(kv["sower_moved_day"])
        if workers:
            k="sown this season, sower's hearth at sowing "+dist(sthen)
            c[(B,k)]+=amt
            if sthen!=-1 and sthen<=W:
                c[(B,"  ...near when sown: sower now "+dist(snow)+(", camp moved since" if moved>sown else ", no camp move"))]+=amt
            alive=[x for x in workers if x>=0]
            c[(B,"  workers' nearest hearth now "+(dist(min(alive)) if alive else "none alive/no hearth"))]+=amt
            per_world[wn]["sown"]+=amt
        else:
            c[(B,"grew back unsown, %d+ years since sown"%((day-sown)//360))]+=amt
            c[(B,"grew back unsown, sower's hearth at sowing "+dist(sthen))]+=amt
            per_world[wn]["regrow"]+=amt
print("fallen by band", dict(sorted(tot.items())), "all", sum(tot.values()))
for b in ("band1","band2"):
    n=tot[int(b[-1])]; print(f"\n{b}: {n}")
    for (bb,k),v in sorted(c.items()):
        if bb==b: print(f"  {v:>8} {100*v/n:5.1f}%  {k}")
