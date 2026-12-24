import glob
def LOGS(b): return sorted(glob.glob(f'/Volumes/Projects/victris/logs/{b}/{b}-2026-1*.jsonl')+glob.glob(f'/Volumes/Projects/victris/logs/{b}/{b}-2027-*.jsonl'))[-2:]
def LINES(b):
    for f in LOGS(b): yield from open(f)
import json,time,sys,collections
L='/Volumes/Projects/victris/logs/%s/%s-2026-12-22.jsonl'
B=('shock-trooper','quarter-master','spy-master')
def P(a,q): a=sorted(a); return a[min(len(a)-1,int(len(a)*q))] if a else 0
def scan():
    songs=[];v9=0
    for b in B:
        for l in LINES(b):
            if '"t":"match"' in l:
                d=json.loads(l)
                if 'songbird' in (d.get('opponent') or '') or 'sonbird' in (d.get('opponent') or ''): songs.append((b,d['match']))
                if b=='spy-master' and '"version":"v9"' in l: v9+=1
    return set(songs),v9
seen=set(open(sys.argv[1]).read().split()) if len(sys.argv)>1 else set()
target=int(sys.argv[2]) if len(sys.argv)>2 else 15
while True:
    s,v9=scan(); new=[x for x in s if x[1] not in seen]
    if new or v9>=target: print('NEW_SONGBIRD',new,'v9_matches',v9); break
    time.sleep(15)
