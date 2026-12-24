# replay.py MARSHAL PLAYBOOK LOGDIR FIGHT...: plays recorded matches' frames into the link as the gateway would and checks that each tick gets exactly one final turn
import subprocess,sys,json,gzip,time,threading,queue
p=subprocess.Popen([sys.argv[1],'--bot','foot-soldier','--version','test','--playbooks',sys.argv[2],'--log-dir',sys.argv[3],'--stdio','--provisional'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
q=queue.Queue(); threading.Thread(target=lambda:[q.put((time.monotonic(),json.loads(l))) for l in p.stdout],daemon=True).start()
send=lambda m:(p.stdin.write(json.dumps(m,separators=(',',':'))+'\n'),p.stdin.flush())
T=[]; twice=late=0; time.sleep(4)
for f in sys.argv[4:]:
    for l in gzip.open(f,'rt'):
        d=json.loads(l)
        if d.get('t')!='in': continue
        m=d['msg']; k=m.get('type')
        if k not in('hello','observation','end'): continue
        t=time.monotonic(); send(m)
        if k!='observation': time.sleep(.3); continue
        prov=0
        while True:
            try: at,r=q.get(timeout=2)
            except queue.Empty: late+=1; print('NO ANSWER',m['tick']); break
            if r.get('provisional'): prov+=1; continue
            if 'type' in r: continue
            if r.get('tick')!=m['tick']: twice+=1; print('turn for',r,'at',m['tick']); continue
            T.append((at-t)*1000); break
        time.sleep(.05)
    while not q.empty():
        _,r=q.get()
        if 'type' not in r and not r.get('provisional'): twice+=1; print('left over',r)
p.stdin.close(); print('exit',p.wait(10)); T.sort(); print(len(T),'turns, median',round(T[len(T)//2]),'99%',round(T[int(len(T)*.99)]),'worst',round(T[-1]),'over 800:',sum(x>800 for x in T),'second turns',twice,'none',late)
