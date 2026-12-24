#!/bin/zsh
# costly5.sh DIR FULLLIST COSTLY STORE OUT THREADS: 5-tick costly list (README 12:10 AM), nice 19
setopt NO_BG_NICE
F=/Users/me/Projects/victris/fill; BIN=${BIN:-$F/grow3-c4fbdf637}
cd $F/$1
nice -n 19 $BIN --list $2 --ticks $3 --ticks-order 1 --maxdist 6 --max 5 --bound 1 --slabs 0 --vs songbirdx_com --entries 6000000 --threads $6 --budget 60 --one-bits 24 --near-bits 24 --store $F/$4 --store-min 4 --store-merge 3000000 --pairs 0 --out $5.jsonl >> $5.log 2>> $5.err &
pid=$!; echo $pid > $5.pid
prev=$(cat $5.jsonl 2>/dev/null | wc -l | tr -d ' '); t0=$(date +%s)
echo "# start $(date '+%F %T') pid $pid list $3 threads $6 bin $BIN" >> $5.rate
while kill -0 $pid 2>/dev/null; do
  sleep 60
  n=$(cat $5.jsonl 2>/dev/null | wc -l | tr -d ' ')
  rss=$(ps -o rss= -p $pid | awk '{printf "%.0f", $1/1024}')
  echo "$(date '+%T') $(( ($(date +%s)-t0)/60 ))min $n $((n-prev))/min load $(sysctl -n vm.loadavg | awk '{print $2}') rss ${rss}MB swap $(sysctl -n vm.swapusage | awk '{print $6}')" >> $5.rate
  prev=$n
done
wait $pid; echo "# end $(date '+%F %T') exit $? lines $(wc -l < $5.jsonl)" >> $5.rate
