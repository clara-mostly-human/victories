#!/bin/zsh
# whole.sh TAG QOS MILLS... : all 108 at 4 ticks to the end, with so many feeding threads of that class; EXTRA="--beside 4 --beside-qos 25"
cd /Users/me/Projects/victris/race; t=$1; q=$2; shift 2
for m in "$@"; do rm -f runs/${t}_$m.done
  BIN=grow3-m7 QOS=$q MILLS=$m ./all4.sh ${t}_$m 32 --mill-mem $((2700*m+1500)) --mill-duos $((8192/m)) --mill-misses $((32768/m)) --mill-most $((262144/m)) ${=EXTRA}
  python3 grp.py ${t}_$m; uptime | sed 's/.*load/load/'; done
