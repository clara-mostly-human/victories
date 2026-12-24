#!/bin/zsh
# round.sh MAP START.json OUTDIR RATE BATCHES EXACT FILES...: lays lesson files out and trains START on them, without (plain.json) and with 3% exact answers (exact.json)
cd /Users/me/Projects/victris/accel; M=$1; S=$2; O=$3; R=$4; K=$5; X=$6; shift 6; mkdir -p $O; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python
[ -e $O/sp/test.bin ] || nice -n 5 target/release/netbench spread $M $O/sp 8 4 $@ || exit 1
for v in exact:0.03 plain:0; do echo "== ${v%:*} $(date +%T)"; nice -n 5 $PY src/mlx_tune.py $S $O/${v%:*}.json $O/sp $X ${v#*:} $K $R 1 || exit 1; done; date +%T
