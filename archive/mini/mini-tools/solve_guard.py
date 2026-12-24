# Runs beside one position solver (process id given): alternates it on/off in equal blocks for the first hour, compares the live bots' lines a move and lost turns
# between the blocks, and stops it if they get worse. Ends (and so wakes me) on a stop, on the end of the comparison, or when an upload is due.
#   solve_guard.py PID blocks N SECONDS     on/off blocks, then leaves it running
#   solve_guard.py PID run SECONDS          runs on, watches, ends after SECONDS
import json,sys,os,time,signal,glob,subprocess,re,datetime as dt,statistics as st
P=int(sys.argv[1]); RUN='/Volumes/Projects/victris-solve1-run/'; V='/Volumes/Projects/victris/'; BL=RUN+'blocks.jsonl'
BOTS=('spy-master','shock-trooper','quarter-master','foot-soldier','field-marshal')
def alive():
    try: os.kill(P,0); return True
    except ProcessLookupError: return False
def rows(t0):
    for b in BOTS:
        mp={}
        for f in sorted(glob.glob(f'{V}logs/{b}/{b}-*.jsonl'))[-2:]:
            for l in open(f,errors='ignore'):
                if '"t":"hello"' in l: d=json.loads(l); mp[d['match']]=d['map'][:3]
                elif '"t":"tick"' in l and '"why":"pv' in l:
                    d=json.loads(l)
                    if d['ts']>=t0*1000: yield b,d['match'],mp.get(d['match'],'?'),d['ts']/1000,(d['fresh'] or 0)/1000,d['us']/1000,None
                elif '"t":"match"' in l:
                    d=json.loads(l)
                    if d['ts']>=t0*1000: yield b,d['match'],mp.get(d['match'],'?'),d['ts']/1000,0,0,d['charge_ms']['lost_turns']
def wakes():
    o=subprocess.run(['pmset','-g','log'],capture_output=True,text=True,errors='ignore').stdout
    return [dt.datetime.strptime(m[1],'%Y-%m-%d %H:%M:%S %z').timestamp() for m in re.finditer(r'(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d [-+]\d{4}) [^\n]*Display is turned on',o)]
def blocks(): return [json.loads(l) for l in open(BL)] if os.path.exists(BL) else []
def compare(pr=False):
    B=blocks(); 
    if not B: return {},[],{}
    c={}; g={}; late={0:[],1:[]}; W=wakes()
    for b,m,mp,t,f,ms,lost in rows(B[0]['a']):
        k=next((x['on'] for x in B if x['a']+5<=t<=x['b']),None)
        if k is None: continue
        if lost is not None: continue
        c.setdefault(b,{0:[],1:[]})[k].append(f); g.setdefault((b,m,mp),{0:[],1:[]})[k].append(f)
        if ms>500 and not any(-3<=t-w<=6 for w in W): late[k].append((b,m,round(ms),time.strftime('%H:%M:%S',time.gmtime(t))))
    # the same game in both states: the fairest comparison
    r={}
    for b in BOTS:
        num=den=n=0
        for (bb,m,mp),v in g.items():
            if bb==b and len(v[0])>=15 and len(v[1])>=15:
                w=min(len(v[0]),len(v[1])); num+=w*st.mean(v[1]); den+=w*st.mean(v[0]); n+=1
        r[b]=(round(num/den,3) if den else None,n)
        if pr and b in c: print(b,'off',len(c[b][0]),round(st.mean(c[b][0])) if c[b][0] else '-','on',len(c[b][1]),round(st.mean(c[b][1])) if c[b][1] else '-','same games on/off',r[b])
    if pr: print('moves over 500 ms, off',late[0],'on',late[1])
    return r,late,c
def mb():
    o=subprocess.run(['footprint','-p',str(P)],capture_output=True,text=True).stdout; m=re.search(r'Footprint: ([\d.]+) ([KMG])B',o)
    return float(m[1])*{'K':1/1024,'M':1,'G':1024}[m[2]] if m else 0
def check():
    if not alive(): return 'the solver has ended'
    if os.path.exists(V+'data/run/batch.pause'): return 'batch.pause is there'
    m=mb()
    if m>2300: return f'solver memory {m:.0f} MB'
    s=subprocess.run(['sysctl','-n','vm.swapusage'],capture_output=True,text=True).stdout; fr=float(re.search(r'free = ([\d.]+)',s)[1])
    print(time.strftime('%H:%M:%S',time.gmtime()),f'solver {m:.0f} MB, swap free {fr:.0f} MB',flush=True)
    if fr<400: return f'swap free {fr:.0f} MB'
def stop(why):
    print('STOP:',why,flush=True)
    if alive(): os.kill(P,signal.SIGCONT); os.kill(P,signal.SIGTERM)
    compare(True); sys.exit()
def spell(sec,on):
    a=time.time()
    if on: os.kill(P,signal.SIGCONT)
    else: os.kill(P,signal.SIGSTOP)
    while time.time()-a<sec:
        time.sleep(min(20,sec)); w=check()
        if w: stop(w)
    if sys.argv[2]=='blocks': open(BL,'a').write(json.dumps({'on':int(on),'a':a,'b':time.time()})+'\n')
if __name__=='__main__':
    if sys.argv[2]=='report': compare(True); sys.exit()
    if sys.argv[2]=='blocks':
        n,sec=int(sys.argv[3]),float(sys.argv[4])
        for i in range(n):
            spell(sec,(i%4) in (0,3))      # on off off on
            if i%4==3:
                r,late,c=compare(True)
                bad=[b for b,(x,k) in r.items() if x and x<0.9 and k>=4]
                if bad: stop(f'fewer lines a move: {bad} {r}')
                if len(late[1])>=len(late[0])+4: stop('more late moves')
        os.kill(P,signal.SIGCONT); print('COMPARISON DONE, solver running on')
    else: spell(float(sys.argv[3]),True); print('UPLOAD DUE')
