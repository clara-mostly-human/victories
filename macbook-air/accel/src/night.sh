#!/bin/zsh
# night.sh OUTDIR RATE BATCHES EXACT FILES...: lays the lesson files out and trains tonight's columns network on them, without and with 3% exact answers
cd /Users/me/Projects/victris/accel; O=$1; R=$2; K=$3; X=$4; shift 4; mkdir -p $O; S=data/columns.w512x256.s1.json; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python
nice -n 8 target/release/netbench spread columns-21 $O/sp 8 4 $@ || exit 1
for v in plain:0 exact:0.03; do echo "== ${v%:*}"; nice -n 5 $PY src/mlx_tune.py $S $O/${v%:*}.json $O/sp $X ${v#*:} $K $R 1 || exit 1; done
date +%T
