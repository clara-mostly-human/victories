#!/bin/sh
# spy-master: stop after its match; while it is off, run 2cbd9c1af's memory (footprint) and shots tests (150 s cap); resume the same v10.
S=/private/tmp/claude-501/s/780094771699/scratchpad; V=/Volumes/Projects/victris; F=$V/data/bin/fleet
p=$(pgrep -f 'releases/.*/marshal --bot spy-master' | head -1)
$F stop spy-master --reason "restart of the same v10 to free GPU-search memory, with the leak fix's two tests in the pause; coordinator's go" || exit 1
while pgrep -f 'releases/.*/marshal --bot spy-master' | grep -qx "$p"; do sleep 2; done; date -u +"%T old engine gone; tests"
cd /Volumes/Projects/victris-v10fix/field-marshal
python3 -I -c "
import subprocess,sys
try: sys.exit(subprocess.run(sys.argv[1:],timeout=150).returncode)
except subprocess.TimeoutExpired: print('TIMEOUT 150 s'); sys.exit(9)" env GPUSEARCH_NETS=$V/data/scout-nets/big-gpu-night cargo test --release -p victris-gpusearch --test memory --test shots -- --nocapture --test-threads=1 > $S/v10fix-tests-paused.txt 2>&1; echo "tests exit $?"
$F resume spy-master; date -u +"%T resumed"
n=0; until pgrep -f 'releases/.*/marshal --bot spy-master' >/dev/null || [ $n -gt 120 ]; do sleep 2; n=$((n+2)); done; q=$(pgrep -f 'releases/.*/marshal --bot spy-master'); sleep 8
date -u +"%T new engine $q"; footprint -p $q | grep -m1 Footprint; $F status | grep spy-master
grep -E "MB before|differ|test result|panicked|TIMEOUT" $S/v10fix-tests-paused.txt
