#!/bin/zsh
# open9.sh: open map: r7/open-wide taught on with 617,528 new 3,200-line positions, and as a control the same batches without them
cd /Users/me/Projects/victris/accel
source <(sed -n '/^cd /p;/^export/p;/^C=/p' src/next2.sh); O=data/fix-open; XO=data/exact/lay-a1; mkdir -p data/r8
while pgrep -f src/round9b.sh > /dev/null; do sleep 1; done
r() { echo "== r8/$1 $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $2 data/r8/$1.json $3 $XO 0 $4 $5 1 | grep "$4 batches"; }
r open-new data/r7/open-wide.json $O/sp5,$O/sp6,$O/deep5,$O/deep6 40000 0.0005
sed -i '' 's#^gpu-open-wide .*#gpu-open-new arena-21 data/r8/open-new.json data/next-open/plain.json 2000 500 360 400#' out/m/queue.txt
r open-same data/r7/open-wide.json $O/sp5,$O/deep5,$O/deep6 40000 0.0005
for g in sp5 sp6 deep5; do GPU=1 $PY src/ens.py $O/$g/test.bin data/next-open/plain.json data/mix-open/both.json data/r7/open-wide.json data/r8/open-same.json data/r8/open-new.json; done
date +%T
