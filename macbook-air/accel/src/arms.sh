#!/bin/zsh
# arms.sh OUTDIR START ORDINARY ARM...: ARM = NAME:LAY:SHARE:BATCHES (SHARE 0: the control)
cd /Users/me/Projects/victris/accel; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python; O=$1; S=$2; N=$3; shift 3; mkdir -p $O
for v in $@; do n=${v%%:*}; r=${v#*:}; l=${r%%:*}; r=${r#*:}; sh=${r%%:*}; b=${r#*:}
  echo "== $n: $l share $sh batches $b"; nice -n 5 $PY ${TUNE:-src/mlx_tune.py} $S $O/$n.json $N $l $sh $b 0.0002 1 | awk '{l[NR]=$0} END{print l[2]; print l[3]; for(i=NR-3;i<=NR;i++) print l[i]}'; done
