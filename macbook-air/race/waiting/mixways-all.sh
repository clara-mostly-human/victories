cd ~/Projects/victris/race/waiting
for k in 1 2 3 4; do python3 -I between.py 110 sh mixways.sh > turns/log3.txt 2>&1; cat turns/log3.txt; grep -q ALL turns/log3.txt && break; sleep 5; done
wc -l turns/mixways.txt
