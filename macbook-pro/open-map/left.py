# python3 -I left.py TICKS.txt OUT.jsonl: the lines of TICKS that have no answer in OUT yet; a cut-off last line of OUT is taken off first
import json,sys,os
t,o=sys.argv[1:]; done=set(); good=b''
if os.path.exists(o):
    for l in open(o,'rb'):
        try: r=json.loads(l)
        except ValueError: continue
        if not l.endswith(b'\n'): continue
        good+=l; done.add((r['g'],str(r['t'])))
    open(o,'wb').write(good)
for l in open(t):
    if tuple(l.split()[:2]) not in done: print(l,end='')
