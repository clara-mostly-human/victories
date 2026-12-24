#!/usr/bin/env python3
# start MAP: the 1-based line of MAP.txt to start the next run at (highest list line seen in any MAP5*.jsonl, minus 16)
# bad FILE...: exit 0 (and print the line) if any position's store row has other_worth > 0 or held_other > 0
import json,sys,glob,os
D=os.path.dirname(os.path.abspath(__file__))
def rows(f):
    for l in open(f):
        try: d=json.loads(l)
        except Exception: continue
        if isinstance(d,dict): yield d
if sys.argv[1]=='start':
    m=sys.argv[2]; ver=sys.argv[3] if len(sys.argv)>3 else '5'
    idx={os.path.splitext(os.path.basename(p.strip()))[0]:i+1 for i,p in enumerate(open(f'{D}/{m}.txt'))}
    G=0
    for f in glob.glob(f'{D}/{m}{ver}*.jsonl'):
        seen=set()
        for d in rows(f):
            g=d.get('g')
            if g not in seen: seen.add(g); G=max(G,idx.get(g,0))
    print(max(1,G-16))
elif sys.argv[1]=='faults':
    # append every position with other_worth / held_other > 0 not yet in faults.txt; print how many were new
    fp=f'{D}/faults.txt'
    have=set()
    if os.path.exists(fp):
        for l in open(fp):
            try: d=json.loads(l.split('\t')[1]); have.add((d['g'],d['t'],d['x']))
            except Exception: pass
    new=0
    with open(fp,'a') as out:
        for f in sys.argv[2:]:
            for d in rows(f):
                s=[r['store'] for r in d.get('rows',[]) if isinstance(r,dict) and 'store' in r]
                k=(d.get('g'),d.get('t'),d.get('x'))
                if s and (s[0].get('other_worth',0)>0 or s[0].get('held_other',0)>0) and k not in have:
                    have.add(k); new+=1
                    out.write(os.path.basename(f)+'\t'+json.dumps({'g':k[0],'t':k[1],'x':k[2],'hp':d.get('hp'),'dist':d.get('dist')})+'\t'+json.dumps(s[0])+'\n')
    print(new)
else:
    for f in sys.argv[2:]:
        for d in rows(f):
            s=[r['store'] for r in d.get('rows',[]) if isinstance(r,dict) and 'store' in r]
            if s and (s[0].get('other_worth',0)>0 or s[0].get('held_other',0)>0):
                print(json.dumps({k:d.get(k) for k in ('g','t','x')}), json.dumps(s[0])); sys.exit(0)
    sys.exit(1)
