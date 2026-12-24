# after the 97 turns: speed, then places, then the open map's speed test with fused steps; between ladder games only
cd ~/Projects/victris/race/waiting
while pgrep -f bundle/run97-all.sh > /dev/null; do sleep 3; done
for s in speed places fleet3; do for k in $(seq 1 15); do python3 -I between.py 280 sh ../bundle/$s.sh > turns/b/log-$s.txt 2>&1; cat turns/b/log-$s.txt; grep -q "^ALL" turns/b/log-$s.txt && break; sleep 5; done; done
