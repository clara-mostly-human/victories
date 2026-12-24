# removes the file hold once the measurement is over and no scout is in a game against a songbird
import json,time,subprocess as sp,os
def busy(b):
    last=None
    for l in open(f'/Volumes/Projects/victris/logs/{b}/{b}-{time.strftime("%Y-%m-%d",time.gmtime())}.jsonl'):
        if '"t":"hello"' in l or '"t":"match"' in l: last=l
    return bool(last) and '"t":"hello"' in last and 'birdx' in last

end=time.time()+300
while time.time()<end and any(busy(b) for b in('spy-master','shock-trooper','quarter-master')): time.sleep(3)
print('quiet',time.strftime('%T',time.gmtime()))
