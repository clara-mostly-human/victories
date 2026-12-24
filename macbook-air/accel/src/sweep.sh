#!/bin/zsh
# sweep.sh: how much of each batch, and how many batches, of the solver's own answers
cd /Users/me/Projects/victris/accel; PY=/private/tmp/claude-502/s/972169237430/scratchpad/mlxenv/bin/python; S=data/columns.w512x256.s1.json; mkdir -p data/exact/r2
for v in all:0.03:4000 act:0.03:4000 act:0.1:4000 all:0.1:4000 act:0.03:12000 act:0.1:12000; do k=${v%%:*}; r=${v#*:}; sh=${r%%:*}; b=${r#*:}
  echo "== $k share $sh batches $b"; nice -n 5 $PY src/mlx_tune.py $S data/exact/r2/$k-$sh-$b.json data/sp-columns-more data/exact/lay-s-$k $sh $b 0.0002 1 | awk '/^before/{p=0} /batches/{p=0} {l[NR]=$0} END{for(i=NR-3;i<=NR;i++) print l[i]}'; done
