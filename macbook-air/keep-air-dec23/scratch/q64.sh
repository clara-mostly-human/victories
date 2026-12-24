cd /Users/me/Projects/victris/race; S=/private/tmp/claude-502/s/621602841417/scratchpad
t() { /usr/bin/time ./cpurun.sh columns-21 runs/easy100.jsonl runs/cpu_$1.jsonl 300 $2 2>&1 | awk -v n="$1" '{print n,$0}'; }
t alone10 10
(./strun.sh grow3-wave84 runs/quick180.jsonl bes "SIZE=180 PLANS=150 NODES=2.2 LASTS=1.2 STRIPS=1.6 CELLS=45" "--wave-fill 0.9 --wave-thin 300"; ./strun.sh grow3-wave84 runs/quick180.jsonl bes "SIZE=180 PLANS=150 NODES=2.2 LASTS=1.2 STRIPS=1.6 CELLS=45" "--wave-fill 0.9 --wave-thin 300") &
sleep 2; t beside8 8; date; wait; date; echo ALL
