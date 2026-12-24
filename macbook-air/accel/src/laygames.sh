#!/bin/zsh
# laygames.sh MAP DIR FILES...: whole games for score.py, every file on its own (CORNER=2 for lessons played with the live shots)
cd /Users/me/Projects/victris/accel; m=$1 d=$2; shift 2; mkdir -p $d
for f in $@; do n=$d/$(basename $f .az); rm -f $n.i32; KIND=$n.i32 MIX=0 ALL=$n.txt target/release/netbench spread $m $n.z 1 1 $f > /dev/null; MIX=1 ALL=$n.txt target/release/netbench spread $m $n.q 1 1 $f > /dev/null; done; wc -l $d/*.txt | tail -1
