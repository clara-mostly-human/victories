cd /Users/me/Projects/victris/race
for c in "1 0.7" "2 0.7" "3 0.7" "2 0.4"; do set -- ${=c}
./strun.sh grow3-wave84 runs/easy100.jsonl ea$1f$2 "SIZE=40 PLANS=90" "--wave-again $1 --wave-thin 300 --wave-fill $2"; done
date; echo ALL
