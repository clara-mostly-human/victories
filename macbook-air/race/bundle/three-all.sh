cd ~/Projects/victris/race/waiting
until [ $(grep -c " t[0-9]* exit 0" ../bundle/built.txt) -ge 3 ]; do sleep 5; done
for k in $(seq 1 30); do python3 -I between.py 280 sh ../bundle/three.sh > turns/b/log-three.txt 2>&1; cat turns/b/log-three.txt; grep -q "^ALL" turns/b/log-three.txt && break; sleep 5; done
