cd ~/Projects/victris/race/waiting
for k in $(seq 1 12); do python3 -I between.py 280 sh ../bundle/run97.sh > turns/b/log.txt 2>&1; cat turns/b/log.txt; grep -q "^ALL" turns/b/log.txt && break; sleep 5; done
wc -l turns/b/*.jsonl
