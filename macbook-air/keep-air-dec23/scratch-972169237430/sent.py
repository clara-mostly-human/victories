import json,glob,os
P='/Users/me/.claude/projects/-Users-mike-Projects-victris/'
sent={}
for t in glob.glob(P+'*.jsonl'):
    for l in open(t,errors='replace'):
        if 'SendUserFile' not in l: continue
        try: m=json.loads(l).get('message',{}).get('content',[])
        except Exception: continue
        if isinstance(m,str): continue
        for b in m:
            if b.get('type')=='tool_use' and b.get('name')=='SendUserFile':
                for f in b['input'].get('files',[]): sent.setdefault(os.path.basename(f),set()).add((os.path.basename(t)[:8],f))
def ok(n): return n.startswith(('nets-','lessons','pillars-21','columns-21','own-less','gpu-s','exact','batch','big-net','kit','match','arena','deeper','cores')) or 'earned' in n
for n in sorted(sent):
    if ok(n):
        for s,f in sorted(sent[n]): print(s,f, os.path.getsize(f) if os.path.isfile(f) else 'NOT HERE NOW')
