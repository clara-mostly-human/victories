#!/bin/sh
# spy-master only: finish its match, pause, v11 metal test on v10's build, switch on a pass, resume. shock-trooper untouched; no timing runs.
S=/private/tmp/claude-501/s/780094771699/scratchpad; G=$S/gpuceil; V=/Volumes/Projects/victris; D=$(date -u +%F); F=$V/data/bin/fleet
say() { echo "$(date -u +%T) $*"; }
idle() { tail -300 $V/logs/$1/$1-$D.jsonl | grep -E '"t":"(match|hello|tick)"' | tail -1 | grep -q '"t":"match"'; }
cd $V && $F stop spy-master --reason "v11 switch and its load-and-agree test (coordinator)" || exit 1
nohup sh -c "sleep 480; cd $V; $F resume spy-master; echo \$(date -u +%T) watchdog resumed spy-master >> $S/switch-v11.log" >/dev/null 2>&1 &
WD=$!
while tail -1 $G/gaps9.log | grep -q " gap: "; do sleep 1; done; pkill -f "gaps9.py q19.json"
until idle spy-master; do sleep 2; done; say "spy-master idle; v11 metal test"
cd /Volumes/Projects/victris-v10d/field-marshal
python3 -I -c "
import subprocess,sys
try: sys.exit(subprocess.run(sys.argv[1:],timeout=150).returncode)
except subprocess.TimeoutExpired: print('TIMEOUT 150 s'); sys.exit(9)" env GPUSEARCH_NETS=$V/data/scout-nets/big-gpu-v11 cargo test --release -p victris-gpusearch --test metal -- --nocapture --test-threads=1 > $S/v11-metal-paused.txt 2>&1; rc=$?
grep -E "^test |test result|TIMEOUT" $S/v11-metal-paused.txt | tail -8; cd $V
if [ $rc = 0 ]; then python3 -I -c "import json;p='$G/q19.json';q=[i for i in json.load(open(p)) if i[0]!='v11-metal'];json.dump(q,open(p,'w'))"; sh $S/spy-to-v11.sh "metal test passed in spy-master's pause"; say "v11 deployed"; else say "METAL FAILED (rc $rc): staying on v10"; fi
$F resume spy-master; kill $WD 2>/dev/null; say "spy-master resumed"
(cd $G && nohup python3 -I gaps9.py q19.json >/dev/null 2>&1 &); $F status | grep spy-master
