#!/bin/zsh
# fill9.sh DIR LIST NAME BIN: every-shot fill (store VERSION 11), exact README command, one store per list.
setopt NO_BG_NICE
F=/Users/me/Projects/victris/fill
dir=$1; list=$2; name=$3; BIN=$4; GRADE=${5:---grade 7}
cd $F/$dir
nice -n 19 $BIN --list $list --all-ticks 1 --maxdist 6 --max 3 --bound 1 --vs songbirdx_com --entries 1500000 --threads ${THREADS:-4} --budget 90 --one-bits 23 --near-bits 22 ${=GRADE} --store $F/$name.store --store-min 2 --store-merge 3000000 --pairs 0 --out $name.jsonl >> $name.log 2>> $name.err &
pid=$!; echo $pid > $name.pid
prev=$(cat $name.jsonl 2>/dev/null | wc -l | tr -d ' '); t0=$(date +%s)
echo "# start $(date '+%F %T') pid $pid list $list bin $BIN" >> $name.rate
while kill -0 $pid 2>/dev/null; do
  sleep 60
  n=$(cat $name.jsonl 2>/dev/null | wc -l | tr -d ' ')
  echo "$(date '+%T') $(( ($(date +%s)-t0)/60 ))min $n $((n-prev))/min load $(sysctl -n vm.loadavg | awk '{print $2}')" >> $name.rate
  prev=$n
done
wait $pid; echo "# end $(date '+%F %T') exit $? lines $(wc -l < $name.jsonl)" >> $name.rate
