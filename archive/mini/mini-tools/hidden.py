# per map: a version's hidden gun shots and blind frost, beside its opponents'
import sqlite3,json,subprocess,sys,os
S='/private/tmp/claude-501/s/780094771699/scratchpad/'
c=sqlite3.connect('file:/Volumes/Projects/victris/data/fleet.db?mode=ro',uri=True)
for a in sys.argv[1:]:
    b,v=a.split(':')
    for mp in ('columns-21','pillars-21'):
        T=[[0]*8,[0]*8]; n=miss=h=0
        for (m,) in c.execute("select match_id from matches where bot=? and version=? and map=? and coalesce(voided,0)=0 and result is not null and not (version='v16' and bot='spy-master' and started_ms<1798037767000)",(b,v,mp)):
            f=S+f'zonecount-replays/{m}.jsonl'
            if not os.path.exists(f) or not os.path.getsize(f): miss+=1; continue
            g,fr=[json.loads(subprocess.run([S+'zonecount/target/release/'+p,f],capture_output=True,text=True).stdout) for p in('guncount','frostcount')]
            n+=1; h+=g['hidden']; me=g['bots'].index(b)
            for t,i in ((0,me),(1,1-me)):
                x=g['s'][i]['blind']; y=fr['s'][i]['blind']; z=g['s'][i]['seen']
                for k,q in enumerate((x['fired'],x['hit'],x['damage'],y['thrown'],y['hit'],z['fired'],z['hit'],x['off_wall'])): T[t][k]+=q
        if n:
            for w,t in zip((a,'  opponents'),T): print(mp,w,'games',n,'missing',miss,'hidden ticks',h//n,'| hidden gun a game %.1f fired %.1f hit %.1f hp (%d of %d, %d off a wall) | blind frost %d of %d | gun in sight %d of %d'%(t[0]/n,t[1]/n,t[2]/n,t[1],t[0],t[7],t[4],t[3],t[6],t[5]))
