cd ~/Projects/victris/race/waiting
for k in 1 2 3 4; do python3 -I between.py 110 sh mixat.sh > turns/log2.txt 2>&1; cat turns/log2.txt; grep -q ALL turns/log2.txt && break; sleep 5; done
wc -l turns/mixat.txt
