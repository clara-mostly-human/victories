# one foot-soldier loss: fslost's output file -> guns, pads, zone (ours only, by hp), the duel so far
S=/private/tmp/claude-501/s/780094771699/scratchpad
cat $1; m=$(grep -o "g[0-9]*_[0-9a-f]*" $1 | head -1)
echo "NEW_SONGBIRD [('foot-soldier', '$m')] v9_matches 40" > $S/fsg.txt
sh $S/songgame.sh $S/fsg.txt 2>&1 | grep -v "clean\|: games" | cut -c1-260 | sed -n '2,20p'
python3 -I - $m <<'PY'
import json,gzip,glob,sys,sqlite3
m=sys.argv[1]; hp=None
for l in gzip.open(glob.glob(f'/Volumes/Projects/victris/data/fights/*/{m}-foot-soldier.jsonl.gz')[0],'rt'):
    d=json.loads(l); o=d.get('msg')
    if d['t']=='in' and isinstance(o,dict) and o.get('type')=='observation':
        h=o['self']['hp']; ev=[(e['kind'],e.get('attack'),e.get('damage')) for e in o.get('events',[]) if e['kind']=='zone_damage' or (e['kind']=='hit' and e.get('attack')=='repulsor')]
        if ev and hp is not None and h<hp: print(o['tick'],o['self']['pos'],hp,'->',h,'r',(o.get('zone') or {}).get('radius'),ev)
        hp=h
c=sqlite3.connect('file:/Volumes/Projects/victris/data/fleet.db?mode=ro',uri=True)
print(c.execute("select opponent,map,result from matches where bot='foot-soldier' and version='v37' order by started_ms").fetchall())
for l in open('/private/tmp/claude-501/s/780094771699/scratchpad/mend/duel24.log'):
    if l[0]=='{': d=json.loads(l); print('duel',d['map'],d['result'],d['ticks'],d['a_timeouts'],d['b_timeouts'],d['a_ms']['max'])
PY
date -u +%T
