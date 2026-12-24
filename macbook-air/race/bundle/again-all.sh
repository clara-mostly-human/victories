cd ~/Projects/victris/race/waiting
for k in $(seq 1 15); do python3 -I between.py 280 sh ../bundle/again.sh > turns/b/log-again.txt 2>&1; cat turns/b/log-again.txt; grep -q "^ALL" turns/b/log-again.txt && break; sleep 5; done
