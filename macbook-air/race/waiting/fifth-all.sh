cd ~/Projects/victris/race/waiting
for k in 1 2 3 4; do python3 -I between.py 110 sh fifth.sh > turns/log4.txt 2>&1; cat turns/log4.txt; grep -q ALL turns/log4.txt && break; sleep 5; done

