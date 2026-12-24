cd /Users/me/Projects/victris/race; S=/private/tmp/claude-502/s/621602841417/scratchpad
go() { ./strun.sh grow3-wave85 runs/$1.jsonl $2 "$3" "$4"; python3 -I $S/ws.py $2 | tail -1; }
go easy100 e85a "SIZE=40 PLANS=200" "--wave-fill 0.7 --wave-thin 300 --wave-ahead 200"
go easy100 e85b "SIZE=60 PLANS=200" "--wave-fill 0.7 --wave-thin 600 --wave-ahead 200 --wave-stream 0.7"
date; echo ALL
