import json,sys,glob
base={}
for l in open('/Users/me/Projects/victris/race/runs/wavb.jsonl'):
    q=json.loads(l)
    for r in q['rows']:
        if 'worth' in r: base[(q['g'],q['t'],r['d'])]=(r['worth'],r['secs'],r['pure_nodes']+r['nodes'],r['ones_new'])
for f in sorted(glob.glob('/Users/me/Projects/victris/race/runs/'+sys.argv[1])):
    for l in open(f):
        if '{' not in l: continue
        g,t,j=l.split(' ',2); r=json.loads(j); b=base.get((g,int(t),r['d']))
        if r['d']<4: continue
        print(g[:8],t,'d',r['d'],'waves',r['waves'],'%.3f..%.3f'%(r['lo'],r['hi']),'nodes',r['nodes'][1:],'asked',sum(r['asked']),'cells',r['cells'],'%.2fs'%r['secs'],'| CPU',b and (round(b[0],3),round(b[1],2),b[2],b[3]))
