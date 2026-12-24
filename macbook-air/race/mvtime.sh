#!/bin/zsh
# mvtime.sh [ARGS]: the movement pass over and over; what the GPU itself worked for it a tick, whatever else runs there
cd ~/Projects/victris/movement/field-marshal; R=/Users/me/Projects/victris/race
P=($(pgrep -f "runs/sp_out[0-9]*.in" | xargs -I{} sh -c 'ps -o pid=,comm= -p {}' | grep bin/fed | awk '{print $1}')); [ -n "$P" ] && kill -STOP $P
target/release/movegpu columns-21 --ticks 50 --check 0 --again 14 --linger 1 $@ > $R/runs/mvtime.txt & 
while ! grep -q "all done" $R/runs/mvtime.txt; do sleep 0.3; done
G=$(ioreg -r -c IOAccelerator -l -w0 | grep -B12 'movegpu"' | grep -o '"accumulatedGPUTime"=[0-9]*' | tail -1 | cut -d= -f2)
wait
[ -n "$P" ] && kill -CONT $P
N=$(grep "ticks in one go" $R/runs/mvtime.txt | wc -l); O=$(grep -c "one by one" $R/runs/mvtime.txt)
grep "in one go" $R/runs/mvtime.txt | sort -t, -k3 -n | head -1
echo "own GPU time a tick: $((G / 1e6 / 50 / (N + O))) ms"
