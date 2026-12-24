#!/bin/zsh
# s7k.sh NAME BIN SECONDS TICKS [args]: s7.sh when the GPU is free, stopped after so many seconds
cd /Users/me/Projects/victris/race; n=$1; q=$3; for i in {1..200}; do [ -e ../split/gpu-in-use ] || break; sleep 0.5; done
echo "use-the-airs-whole-chip: 7-tick positions, $q s" > gpu-long-run; rm -f runs/$n.err; (./s7.sh "$@" > /dev/null 2>&1 &)
for i in {1..$((2*q))}; do sleep 0.5; grep -q "^EXIT" runs/$n.err 2>/dev/null && break; [ -e gpu-stop-mine ] && break; done
p=$(pgrep -f "bin/fed/$2 .*runs/$n.jsonl"); [ -n "$p" ] && kill ${=p}; rm -f gpu-long-run
