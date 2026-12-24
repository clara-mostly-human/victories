# prints a line for every finished game in the brain's logs: result, new lines a move in sight and hidden, longest move
import json,glob,time,os,sys,collections
D=os.path.expanduser('~/Projects/victris/race/'); files=[D+'air-bot/logs/foot-soldier/',D+'trees-build/logs/foot-soldier/',D+'next/logs/foot-soldier/']
pos={}; g=collections.defaultdict(list); mp={}
once='once' in sys.argv; first=True; late=[a for a in sys.argv[1:] if a.isdigit()]
def mean(v): return sum(v)//len(v) if v else 0
while True:
    for f in sorted(sum((glob.glob(d+'*.jsonl') for d in files),[])):
        with open(f) as h:
            h.seek(pos.get(f,0))
            while True:
                at=h.tell(); l=h.readline()
                if not l.endswith('\n'): pos[f]=at; break
                d=json.loads(l); m=d.get('match')
                if d.get('t')=='hello': mp[m]=(d['map'],d['opponent'],d.get('playbook'))
                elif d.get('t')=='tick': g[m].append((d.get('why'),d.get('fresh',0),d.get('reused',0),d['us']/1e3,d['tick'],d.get('score') or 0))
                elif 'final_tick' in d:
                    s=[x for x in g[m] if x[0]=='pv-gpu-flow']; u=[x for x in g[m] if x[0]=='pv-gpu-flow-guess']; o=collections.Counter(x[0] for x in g[m] if x[0] not in ('pv-gpu-flow','pv-gpu-flow-guess'))
                    if not first or once: print(time.strftime('%H:%M:%S',time.localtime(d['ts']/1e3)),m,*mp.get(m,()),'result',d.get('result',d.get('winner',d.get('outcome'))),'ticks',d['final_tick'],'| in sight',len(s),'moves, new',mean([x[1] for x in s]),'kept',mean([x[2] for x in s]),'| in sight and undecided',len(o2:=[x for x in s if abs(x[5])<.95]),'moves, new',mean([x[1] for x in o2]),'middle',sorted([x[1] for x in o2] or [0])[len(o2)//2],'| hidden',len(u),'moves, new',mean([x[1] for x in u]),'| longest %.0f ms'%max([x[3] for x in g[m]] or [0]),'| pondered',d.get('pondered'),'| lost turns',d.get('charge_ms',{}).get('lost_turns'),'p50',d.get('charge_ms',{}).get('p50'),'p99',d.get('charge_ms',{}).get('p99'),'| other',dict(o),flush=True)
    first=False
    if once: break
    time.sleep(1)
