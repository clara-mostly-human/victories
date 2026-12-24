cd /Users/me/Projects/victris/race; S=/private/tmp/claude-502/s/621602841417/scratchpad
i=0; for a in "--wave-thin 300" "--wave-thin 300 --wave-fill 0.7" "--wave-thin 500 --wave-fill 0.7"; do i=$((i+1)); ./strun.sh grow3-wave84 runs/easy100.jsonl ez84$i "SIZE=40 PLANS=90" "$a"; python3 -I $S/ws.py ez84$i | tail -1; done; date; echo ALL
