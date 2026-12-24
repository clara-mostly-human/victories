#!/bin/zsh
# next6.sh: open map: corrected lessons (sp5) and the 12,800-line ones (deep5), without the old repaired ones; graded on both kinds
cd /Users/me/Projects/victris/accel; while pgrep -f src/next5.sh > /dev/null; do sleep 1; done
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); O=data/fix-open; XO=data/exact/lay-a1
t() { mkdir -p data/$1; echo "== $1/$2 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py data/next-open/plain.json data/$1/$2.json $3 $XO 0 ${K:-20000} ${LR:-0.0004} 1 | grep 20000; for g in sp5 deep5; do echo "  $g: $(GPU=1 $PY src/ens.py $O/$g/test.bin data/$1/$2.json | tail -1)"; done; }
for g in sp5 deep5; do echo "$g: $(GPU=1 $PY src/ens.py $O/$g/test.bin data/arena.w512x256.s1.json data/next-open/plain.json)"; done
t mix-open both $O/sp5,$O/deep5
t mix-open deep $O/deep5
t mix-open new $O/sp5
date +%T
