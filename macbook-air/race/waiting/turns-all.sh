cd ~/Projects/victris/race/waiting
for k in 1 2 3 4 5 6; do python3 -I between.py 110 sh turns.sh > turns/log.txt 2>&1; cat turns/log.txt; grep -q ALL turns/log.txt && break; sleep 5; done
wc -l turns/*.jsonl
