#!/bin/zsh
# round2.sh START.json OUTDIR RATE BATCHES EXACT ORDINARY[,DIR...]: the next round from laid-out lessons, with 3% exact answers (exact.json) and without (plain.json)
cd /Users/me/Projects/victris/accel; S=$1; O=$2; R=$3; K=$4; X=$5; N=$6; mkdir -p $O; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python
for v in exact:0.03 plain:0; do echo "== ${v%:*} $(date +%T)"; nice -n 5 $PY src/mlx_tune.py $S $O/${v%:*}.json $N $X ${v#*:} $K $R 1 || exit 1; done; date +%T
