# alike.py N FILE [SEED]: N near-alike positions on columns-21 (nothing in the air): the two at tiles near the middle within 6 of each other, few kinds of timers,
# the other stunned for 0 to 2 ticks more, 30 or 60 hp: "is a hit forced?"
import json,random,sys
b='/Users/me/Projects/victris/race/'; N,F=int(sys.argv[1]),sys.argv[2]; R=random.Random(int(sys.argv[3]) if len(sys.argv)>3 else 1)
m=json.loads(open(b+'seven/games/g5112578_65c2f2fd.jsonl').readline())['map_data']
walls={tuple(w) for w in m['walls']} if 'walls' in m else set()
s=json.loads(open(b+'fixed/columns-21.jsonl').readline())['state']; s['areas']=[]; s['projectiles']=[]; T=s['tick']=100
for p in s['pickups']: p['available']=False; p['respawn_tick']=T+50
free=[(x,y) for x in range(4,17) for y in range(4,17) if (x,y) not in walls]; seen=set(); out=[]
while len(out)<N:
    a,c=R.choice(free),R.choice(free)
    if a==c or max(abs(a[0]-c[0]),abs(a[1]-c[1]))>6: continue
    k=(a,c,R.choice((0,0,1)),R.choice((0,3)),R.choice((0,1)),R.choice((0,5)),R.choice((0,8)),R.choice((0,1,2)),R.choice((30,60)))
    if k in seen: continue
    seen.add(k); f,o=s['fighters']
    f.update(pos=list(a),state='idle',state_end=0,hp=100,cooldowns={'dash':k[3],'frostburst':k[5],'move':0,'ranged':k[2],'repulsor':0,'shout':0})
    o.update(pos=list(c),state='stunned' if k[7] else 'idle',state_end=T+k[7] if k[7] else 0,hp=k[8],cooldowns={'dash':k[6],'frostburst':10,'move':k[4],'ranged':4,'repulsor':6,'shout':0})
    out.append(json.dumps({'state':s,'us':0,'game':'a%d'%len(out)}))
open(F,'w').write('\n'.join(out)+'\n')
