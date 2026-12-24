#!/bin/sh
# the plan is fixed here: one engine bot beside the live ones and a pause of the same length in turn, then the line-ups of at most three
python3 -I cores.py cores.log & C=$!; trap 'kill $C' EXIT INT TERM
one() { free=$(memory_pressure | tail -1 | tr -dc 0-9); need=$((($1 + $2) * 6 + 12)); echo "-- $1 $2: $free% of the memory free, needs $need%; $(sysctl -n vm.swapusage); builds running: $(pgrep -f 'rustc|target-test' | wc -l)"
  [ "$free" -ge "$need" ] || { echo "skipped $1 $2"; return; }; sh go.sh bots $1 $2 || exit 1; sleep 5; }
rest() { echo "$(date +%s) bots 0 0" >> parts.log; sleep 33; echo "$(date +%s) end" >> parts.log; }
for i in 1 2 3 4 5 6; do rest; one 0 1; done
for l in "2 0" "2 1" "3 0" "2 0" "2 1" "3 0"; do one $l; sleep 8; done
