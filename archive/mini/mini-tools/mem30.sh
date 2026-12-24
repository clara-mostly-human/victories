#!/bin/sh
# mem30.sh SPEED NETS ROOM MOVES WAY: one speed run; the peak footprint of its process, sampled every 0.5 s, and swap before and after.
sw() { sysctl -n vm.swapusage | sed -E 's/.*used = ([0-9.]+M).*/\1/'; }
echo "swap used before: $(sw)"
"$1" "$2" 450 100 "$3" "$4" "$5" & p=$!; peak=0
while kill -0 $p 2>/dev/null; do m=$(footprint -p $p 2>/dev/null | grep -m1 -o 'Footprint: [0-9.]* [KMG]B' | awk '{v=$2; if($3=="GB")v*=1024; if($3=="KB")v/=1024; printf "%d", v}'); [ "${m:-0}" -gt $peak ] && peak=$m; sleep 0.5; done
wait $p; r=$?
echo "room $3, $4 moves a map, way $5: peak footprint $peak MB; swap used after: $(sw); exit $r"
exit $r
