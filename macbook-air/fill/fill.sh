#!/bin/zsh
# fill.sh DIR LIST [THREADS] [BIN]: fill /Users/me/Projects/victris/fill/songbird7-air.store from DIR/LIST.
# Output DIR/fill.jsonl; rate log DIR/fill.rate every 60 s (clock, minutes, lines, lines in the last minute, load).
F=/Users/me/Projects/victris/fill
dir=$1; list=$2; th=${3:-10}; BIN=${4:-/Users/me/Projects/victris/race/grow3-a0bf36f5e}
cd $F/$dir
$BIN --list $list --all-ticks 1 --maxdist 6 --max 3 --bound 1 --vs songbirdx_com \
  --store $F/songbird7-air.store --store-min 2 --one-bits 23 --entries 1500000 --budget 90 \
  --threads $th --out fill.jsonl >> fill.log 2>> fill.err &
pid=$!; echo $pid > fill.pid
prev=$(cat fill.jsonl 2>/dev/null | wc -l | tr -d ' '); t0=$(date +%s)
echo "# start $(date '+%F %T') pid $pid list $list threads $th bin $BIN" >> fill.rate
while kill -0 $pid 2>/dev/null; do
  sleep 60
  n=$(cat fill.jsonl 2>/dev/null | wc -l | tr -d ' ')
  echo "$(date '+%T') $(( ($(date +%s)-t0)/60 ))min $n $((n-prev))/min load $(sysctl -n vm.loadavg | awk '{print $2}')" >> fill.rate
  prev=$n
done
wait $pid; echo "# end $(date '+%F %T') exit $? lines $(wc -l < fill.jsonl)" >> fill.rate
