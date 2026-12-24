cd ~/Projects/victris/race/waiting
for k in 1 2 3 4; do python3 -I between.py 110 sh chain5.sh > turns/log5.txt 2>&1; cat turns/log5.txt; grep -q ALL turns/log5.txt && break; sleep 5; done

