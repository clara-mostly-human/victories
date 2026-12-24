cd /Users/me/Projects/victris/accel
while [ ! -s data/pair/col1/live1.json ]; do sleep 1; done; sleep 2
echo "pair-col1 columns-21 data/pair/col1/live1.json data/pair/col1/live0.json 6000 500 400 400" >> out/m/queue.txt
while [ ! -s out/m/pair-col1.txt ]; do sleep 2; done; cat out/pair-col1.txt out/m/pair-col1.txt; date +%T
