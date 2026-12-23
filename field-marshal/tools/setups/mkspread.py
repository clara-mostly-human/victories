# args: level, tag, pairs a job, boxes files...; MAP=name for another map, NOT=files whose shapes were tried already  -> jobs of placements x shapes; placements all within DIST tiles
import sys
import json,collections,random,os,patterns as pt
MAP=os.environ.get('MAP','columns-21'); D=os.environ.get('GAMES','games')+'/'+('columns/games' if MAP=='columns-21' else MAP)
lev=float(sys.argv[1]); tag=sys.argv[2]; per=float(sys.argv[3]); C=collections.defaultdict(dict); have=collections.defaultdict(set)
for p in sys.argv[4:]:
    for l in open(p):
        b=json.loads(l)
        if 'stat' in b or b['w']<lev-.15: continue
        o=pt.shape(b)[0]; q=(tuple(b['me']),tuple(b['th'])); C[o][q]=C[o].get(q,0)+1; have[tuple(b['pl'])].add(q)
M=open(D+'/'+sorted(os.listdir(D))[0]).readline(); m=json.loads(M)['map_data']['tiles']
for p in os.environ.get('NOT','').split():
    for l in open(p):
        b=json.loads(l)
        if 'stat' not in b and b['w']>=lev-.15: C[pt.shape(b)[0]].pop((tuple(b['me']),tuple(b['th'])),None)
fl=[(x,y) for y in range(21) for x in range(21) if m[y][x]=='.']
PL=set()
for (x,y) in fl:
    for (x2,y2) in fl:
        if (x,y)==(x2,y2) or max(abs(x-x2),abs(y-y2))>7: continue
        r=min((b[1],b[0],c[1],c[0]) for b,c in (((20-x if i else x,20-y if j else y),(20-x2 if i else x2,20-y2 if j else y2)) for i in (0,1) for j in (0,1)))
        PL.add(r)
def off(pl): return min(pt.turn((pl[3]-pl[1],pl[2]-pl[0]),s) for s in pt.SY)
L=[]; tot=0
for pl in PL:
    c=C.get(off(pl))
    if not c: continue
    L.append({'pl':pl,'c':[list(map(list,q)) for q in c]}); tot+=len(c)
print(len(PL),'placements within 7,',len(L),'with a shape,',sum(map(len,C.values())),'shapes,',tot,'pairs')
random.seed(4); random.shuffle(L); i=0; cur=[]; n=0
def out():
    global i,cur,n
    if cur: open(f'qjobs/{tag}-{i:04d}.q','w').write((f'setup3 --in IN --out OUT --max 3 --least {lev-0.1}\n' if MAP=='columns-21' else f'setup5 --map {MAP} --in IN --out OUT --max 3 --least {lev-0.1}\n')+'\n'.join(json.dumps(v) for v in cur)+'\n')
    i+=1; cur=[]; n=0
for v in L:
    cur.append(v); n+=len(v['c'])
    if n>=per: out()
out(); print(i,'jobs')
