cd /Users/me/Projects/victris/race
for b in 82 79; do ./strun.sh grow3-wave$b runs/easy100.jsonl ez$b "SIZE=40 PLANS=90" ""; grep "memory foot" runs/al_ez$b.err; date; done; echo ALL
