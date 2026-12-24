#!/bin/sh
# At the coordinator's word: both scouts finish their match and do not queue (hard limit 6 minutes from
# shock-trooper going idle); v11's metal test; switch on a pass; then the gap queue runs uninterrupted;
# then both resume. A separate watchdog resumes both at the limit whatever happens here.
S=/private/tmp/claude-501/s/780094771699/scratchpad; G=$S/gpuceil; V=/Volumes/Projects/victris; D=$(date -u +%F); F=$V/data/bin/fleet
say() { echo "$(date -u +%T) $*"; }
idle() { tail -300 $V/logs/$1/$1-$D.jsonl | grep -E '"t":"(match|hello|tick)"' | tail -1 | grep -q '"t":"match"'; }
killq() { pkill -f "gaps9.py q19.json"; pkill -f "victris-next/field-marshal/target/release"; pkill -f "victris-v10d/field-marshal/target/release/deps/metal"; pkill -f "net-cuts/steps"; pkill -f "net-cuts/run.sh"; }
cd $V
$F stop spy-master --reason "v11 switch and its load-and-agree test (coordinator)" || exit 1
$F stop shock-trooper --reason "6-minute pause beside the v11 switch for GPU timings (coordinator); hard limit" || { $F resume spy-master; exit 1; }
say "both told to stop after their match"
while tail -1 $G/gaps9.log | grep -q " gap: "; do sleep 1; done; killq; sleep 1
n=0; until idle shock-trooper; do sleep 2; n=$((n+2)); [ $n -gt 600 ] && break; done
T0=$(date +%s); END=$((T0+360))
nohup sh -c "sleep 360; cd $V; $F resume shock-trooper; $F resume spy-master; echo \$(date -u +%T) watchdog resumed both >> $S/switch-v11.log" >/dev/null 2>&1 &
WD=$!; say "shock-trooper idle; hard limit $(date -u -r $END +%T), watchdog pid $WD"
until idle spy-master; do sleep 2; [ $(date +%s) -gt $((END-60)) ] && break; done
say "spy-master idle; v11 metal test"
cd /Volumes/Projects/victris-v10d/field-marshal
python3 -I -c "
import subprocess,sys
try: sys.exit(subprocess.run(sys.argv[1:],timeout=150).returncode)
except subprocess.TimeoutExpired: print('TIMEOUT 150 s'); sys.exit(9)" env GPUSEARCH_NETS=$V/data/scout-nets/big-gpu-v11 cargo test --release -p victris-gpusearch --test metal -- --nocapture --test-threads=1 > $S/v11-metal-paused.txt 2>&1; rc=$?
grep -E "^test |test result|TIMEOUT" $S/v11-metal-paused.txt | tail -8
cd $V
if [ $rc = 0 ]; then
  python3 -I -c "import json;p='$G/q19.json';q=[i for i in json.load(open(p)) if i[0]!='v11-metal'];json.dump(q,open(p,'w'))"
  sh $S/spy-to-v11.sh "metal test passed in the pause"; say "v11 deployed"
else say "METAL FAILED (rc $rc): staying on v10"; fi
if [ $(date +%s) -lt $((END-30)) ]; then
  say "queue runs until $(date -u -r $((END-20)) +%T)"
  (cd $G && nohup python3 -I gaps9.py q19.json >/dev/null 2>&1 &)
  while [ $(date +%s) -lt $((END-20)) ] && pgrep -f "gaps9.py q19.json" >/dev/null; do sleep 2; done
  while tail -1 $G/gaps9.log | grep -q " gap: " && [ $(date +%s) -lt $((END-20)) ]; do sleep 1; done
  killq; sleep 1
fi
$F resume shock-trooper; $F resume spy-master; kill $WD 2>/dev/null; say "both resumed"
(cd $G && nohup python3 -I gaps9.py q19.json >/dev/null 2>&1 &); sleep 1; tail -1 $G/gaps9.log
$F status | grep -E "shock-trooper|spy-master"
