# removes the file hold once the measurement is over and no scout is in a game against a songbird
import json,time,subprocess as sp,os
def busy(b):
    last=None
    for l in open(f'/Volumes/Projects/victris/logs/{b}/{b}-{time.strftime("%Y-%m-%d",time.gmtime())}.jsonl'):
        if '"t":"hello"' in l or '"t":"match"' in l: last=l
    return bool(last) and '"t":"hello"' in last and 'birdx' in last
while sp.run(['pgrep','-f','engine3/place.sh'],capture_output=True).stdout: time.sleep(3)
end=time.time()+600
while time.time()<end and any(busy(b) for b in('spy-master','shock-trooper','quarter-master')): time.sleep(3)
os.path.exists('/private/tmp/claude-501/s/780094771699/scratchpad/engine3/hold') and os.remove('/private/tmp/claude-501/s/780094771699/scratchpad/engine3/hold'); print('free',time.strftime('%T',time.gmtime()))
