# at50.py BOT VERSION N: waits until that build has N clean games
import sqlite3,time,sys
b,v,n=sys.argv[1],sys.argv[2],int(sys.argv[3])
while True:
    c=sqlite3.connect('file:/Volumes/Projects/victris/data/fleet.db?mode=ro',uri=True); g=c.execute("select count(*) from matches where bot=? and version=? and result is not null and voided=0",(b,v)).fetchone()[0]; c.close()
    if g>=n: print(time.strftime('%T',time.gmtime()),b,v,'has',g,'games'); break
    time.sleep(10)
