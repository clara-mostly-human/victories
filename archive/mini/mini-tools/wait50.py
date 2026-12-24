import sqlite3,time
while 1:
    c=sqlite3.connect('file:/Volumes/Projects/victris/data/fleet.db?mode=ro',uri=True)
    n=c.execute("select count(*) from matches where bot='shock-trooper' and version='v18' and result in ('win','loss','draw') and coalesce(voided,0)=0").fetchone()[0]; c.close()
    if n>=50: print('v18 has',n); break
    time.sleep(20)
