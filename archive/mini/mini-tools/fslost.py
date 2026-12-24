# foot-soldier's losses that aren't in out/air yet: bundles them. Prints FSLOST NAME for each; "watch" waits for the next one
import sqlite3,glob,sys,subprocess as sp,time,json
O='/Volumes/Projects/infra/ha/out/air/'; S='/private/tmp/claude-501/s/780094771699/scratchpad/'
SINCE=float(sys.argv[2]) if len(sys.argv)>2 else 0
def new():
    c=sqlite3.connect('file:/Volumes/Projects/victris/data/fleet.db?mode=ro',uri=True); have=' '.join(glob.glob(O+'*.zip'))
    return [r for r in c.execute("select match_id,version,opponent,map,final_tick,ended_ms from matches where bot='foot-soldier' and result='loss' and ended_ms>? order by ended_ms",(SINCE,)) if r[0].split('_')[0] not in have]
while True:
    n=new()
    if n or sys.argv[1]!='watch': break
    time.sleep(15)
time.sleep(5)
for m,v,o,k,t,e in n:
    name=f"{v}-{k.split('-')[0]}-{m.split('_')[0]}-{o}-loss"; print('FSLOST',m,o,k,t,time.strftime('%T',time.localtime(e/1000))); print(sp.run(['python3','-I',S+'airbundle.py',f'{name}={m}'],capture_output=True,text=True).stdout.strip()[:300])
