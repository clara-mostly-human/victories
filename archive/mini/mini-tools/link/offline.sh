S=/private/tmp/claude-501/s/780094771699/scratchpad/link; M=/Volumes/Projects/victris-link/field-marshal/target/release/marshal; P=/Volumes/Projects/victris/fleet/playbooks/foot-soldier.json
F=$(ls -S $(ls -t /Volumes/Projects/victris/data/fights/2026-12-23/*-foot-soldier.jsonl.gz | sed -n 2,12p) | head -2); rm -rf $S/t; mkdir -p $S/t
python3 -I -c "import json; a=json.load(open('$P')); a['link']={'address':'127.0.0.1:8797','wait_ms':620}; json.dump(a,open('$S/t/book.json','w'))"
cd $S/t; python3 -I $S/brain_server.py --allow 127.0.0.1 --port 8796 --log-dir $S/t/far -- $M --bot foot-soldier --version far --playbooks $P --log-dir $S/t/far --stdio > srv.log 2>&1 & A=$!
python3 -I $S/proxy.py 8797 8796 & B=$!; sleep 1
( sleep 75; kill $A; echo "far side stopped"; sleep 12; python3 -I $S/brain_server.py --allow 127.0.0.1 --port 8796 --log-dir $S/t/far -- $M --bot foot-soldier --version far --playbooks $P --log-dir $S/t/far --stdio >> $S/t/srv.log 2>&1 & echo $! > $S/t/pid2; wait ) & C=$!
python3 -I $S/replay.py $M $S/t/book.json $S/t/near $F
kill $B $A $(cat $S/t/pid2) 2>/dev/null; wait 2>/dev/null
python3 -I - <<'E2'
import json,collections
S='/private/tmp/claude-501/s/780094771699/scratchpad/link/t/near/link.jsonl'; c=collections.Counter(); w=0
for l in open(S):
    d=json.loads(l); c[d['t'],d.get('by')]+=1
    if d['t']=='match': print(d)
print(c)
E2
tail -5 $S/t/srv.log; grep -h '"t":"tick"' $S/t/far/*.jsonl | grep -o '"sync":"[a-z_]*"' | sort | uniq -c; grep -h '"t":"tick"' $S/t/near/foot*.jsonl | grep -o '"sync":"[a-z_]*"' | sort | uniq -c
