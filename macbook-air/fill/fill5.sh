#!/bin/zsh
# fill5.sh LIST THREADS: 5-tick fill (README, c4fbdf637) in fill/columns, store fill/columns5.store
setopt NO_BG_NICE
F=/Users/me/Projects/victris/fill; BIN=${BIN:-$F/grow3-c4fbdf637}
cd $F/columns
nice -n 19 $BIN --list $1 --all-ticks 1 --maxdist 6 --max 5 --bound 1 --slabs 0 --vs songbirdx_com --entries 3000000 --threads $2 --budget 20 --one-bits 24 --near-bits 24 --store $F/columns5.store --store-min 4 --store-merge 3000000 --pairs 0 --out columns5.jsonl >> columns5.log 2>> columns5.err &
pid=$!; echo $pid > columns5.pid
prev=$(cat columns5.jsonl 2>/dev/null | wc -l | tr -d ' '); t0=$(date +%s)
echo "# start $(date '+%F %T') pid $pid list $1 threads $2 bin $BIN" >> columns5.rate
while kill -0 $pid 2>/dev/null; do
  sleep 60
  n=$(cat columns5.jsonl 2>/dev/null | wc -l | tr -d ' ')
  rss=$(ps -o rss= -p $pid | awk '{printf "%.0f", $1/1024}')
  echo "$(date '+%T') $(( ($(date +%s)-t0)/60 ))min $n $((n-prev))/min load $(sysctl -n vm.loadavg | awk '{print $2}') rss ${rss}MB swap $(sysctl -n vm.swapusage | awk '{print $6}')" >> columns5.rate
  prev=$n
done
wait $pid; echo "# end $(date '+%F %T') exit $? lines $(wc -l < columns5.jsonl)" >> columns5.rate
