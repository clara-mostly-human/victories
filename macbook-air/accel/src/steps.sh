#!/bin/zsh
# steps.sh OUTDIR EXACT "RATE:BATCHES ..." FILES...: tonight's columns network on the night's lessons at other rates and lengths (3% exact answers)
cd /Users/me/Projects/victris/accel; O=$1; X=$2; V=(${=3}); shift 3; mkdir -p $O; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python
for f in $@; do cp $f $O/; done; [ -e $O/sp/test.bin ] || nice -n 8 target/release/netbench spread columns-21 $O/sp 8 4 $O/*.az || exit 1
for v in $V; do echo "== $v $(date +%T)"; nice -n 5 $PY src/mlx_tune.py data/columns.w512x256.s1.json $O/r$v.json $O/sp $X 0.03 ${v#*:} ${v%:*} 1 | grep -v "taught ones" || exit 1; done; date +%T
