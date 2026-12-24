cd /Users/me/Projects/victris/race; S=/private/tmp/claude-502/s/621602841417/scratchpad
go() { ./strun.sh grow3-wave84 runs/$1.jsonl $2 "$3" "$4"; python3 -I $S/ws.py $2 | tail -1; }
go quick180 qk0 "SIZE=60 PLANS=90" "--wave-fill 0.7 --wave-thin 300"
go quick180 qk1 "SIZE=60 PLANS=90 WAVE_COLS=4" "--wave-fill 0.7 --wave-thin 300"
go slow20 sl1 "SIZE=20 PLANS=120 WAVE_COLS=4" "--wave-fill 0.7 --wave-thin 300"
go quick180 qk2 "SIZE=60 PLANS=90 WAVE_COLS=1" "--wave-fill 0.7 --wave-thin 300"
date; echo ALL
