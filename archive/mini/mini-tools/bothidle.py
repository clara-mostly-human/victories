# waits up to N seconds until neither GPU bot is in a match, says which it was
import json,glob,sys,time
def busy(b):
    f=sorted(glob.glob(f'/Volumes/Projects/victris/logs/{b}/{b}-202*.jsonl'))[-1]
    with open(f,'rb') as h:
        h.seek(0,2); h.seek(max(0,h.tell()-400000)); L=h.read().split(b'\n')[1:-1]
    for l in reversed(L):
        if b'"t":"match"' in l: return False
        if b'"t":"tick"' in l or b'"t":"hello"' in l: return True
    return None
t=time.time()
while True:
    s={b:busy(b) for b in ('spy-master','shock-trooper')}
    if not any(s.values()) or time.time()-t>=int(sys.argv[1]): break
    time.sleep(0.5)
print(time.strftime('%T',time.gmtime()),'in a match:',s,'waited',round(time.time()-t),'s')
