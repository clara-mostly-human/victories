# few.log: new lines a move of each way against the plain one of the same round and map, and what the live bots made meanwhile
import re,json,collections,glob,statistics as st
S='/private/tmp/claude-501/s/780094771699/scratchpad/'; prev=None; seg=[]; rnd=0
for l in open(S+'mend/few.log'):
    t,x=l.split(' ',1); t=float(t)
    if x.startswith('ROUND'): rnd+=1; prev=None; continue
    m=re.match(r'(\S+-21), 2w2048n512c31(\S*), \d+ moves of 450 ms: (\d+) new lines a move.*?(\d+) batches of (\d+) positions',x)
    if m:
        seg.append((rnd,m[1],m[2] or 'plain',int(m[3]),int(m[4]),int(m[5]),prev or t-17,t)); 
        late=re.search(r'late[^;,]*',x)
    prev=t
base={(r,m):n for r,m,w,n,*_ in seg if w=='plain'}
P=collections.defaultdict(list); B=collections.defaultdict(list)
for r,m,w,n,b,p,*_ in seg:
    if (r,m) in base: P[w,m].append(n/base[r,m]); P[w,'all'].append(n/base[r,m])
    B[w].append((b,p))
for w in ('plain','f256','f512','t8','t8f256','t8f512'):
    print(w,{m:' '.join(f'{x:.2f}' for x in P[w,m])+f' median {st.median(P[w,m]):.2f}' for m in ('arena-21','columns-21','pillars-21') if P[w,m]},'all median %.3f mean %.3f'%(st.median(P[w,'all']),st.mean(P[w,'all'])) if P[w,'all'] else '','batches %.0f of %.0f'%(st.mean(b for b,_ in B[w]),st.mean(p for _,p in B[w])) if B[w] else '')
print('plain lines',sorted((m,n) for (r,m),n in base.items()))
L=collections.defaultdict(list); k={}
for b in ('spy-master','quarter-master','foot-soldier','field-marshal'):
    for f in sorted(glob.glob(f'/Volumes/Projects/victris/logs/{b}/{b}-2026-12-2[34].jsonl')):
        m=None
        for l in open(f):
            if '"t":"hello"' in l: m=json.loads(l).get('map')
            elif '"t":"tick"' in l and '"fresh"' in l:
                d=json.loads(l); t=d['ts']/1000
                if t<seg[0][6] or (d.get('fresh') or 0)<=0: continue
                for s in seg:
                    if s[6]<t<=s[7]: L[b,s[2]].append((m,d['fresh'],d['us'])); break
for b in ('spy-master','quarter-master','foot-soldier','field-marshal'):
    mean=collections.defaultdict(list)
    for (x,w),v in L.items():
        if x==b: [mean[m].append(n) for m,n,_ in v]
    mean={m:st.mean(v) for m,v in mean.items()}
    print(b,{w:f"{st.mean(n/mean[m] for m,n,_ in L[b,w]):.2f} ({len(L[b,w])} moves, {sum(u>560000 for *_,u in L[b,w])} over 560 ms)" for w in ('plain','f256','f512','t8','t8f256','t8f512') if L[b,w]})
