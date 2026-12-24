#!/bin/zsh
# pair.sh NAME MAP START EXACTDIR "LIVE1 FILES" "LIVE0 FILES" "UNSEEN LIVE1 FILES": two 512x256 networks from the same start, with the same number of positions, batches and rate:
# one on lessons played with the live shots (LIVE=1), one on lessons without; graded on whole unseen LIVE=1 games
cd /Users/me/Projects/victris/accel; n=$1 m=$2 s=$3 x=$4
source <(sed -n '/^cd /p;/^export/p' src/next2.sh); D=data/pair/$n; mkdir -p $D
echo "== lay out $(date +%T)"
CORNER=2 nice -n 5 target/release/netbench spread $m $D/live1 8 4 ${=5}; nice -n 5 target/release/netbench spread $m $D/live0 8 4 ${=6}
$PY - $D <<'EOP'
import glob, os, sys
R = 2 * 4 * 128 + 4 * 68 + 4; d = sys.argv[1]; F = {k: sorted(glob.glob(f"{d}/live{k}/e*c*.bin")) for k in (0, 1)}
N = {k: sum(os.path.getsize(f) for f in F[k]) // R // 4 for k in F}; w = min(N.values()); print("positions", N, "-> both", w)
for k in F: # (each file holds positions at random, so cutting every file by the same part is fair)
    if N[k] > w:
        for f in F[k]: os.truncate(f, int(os.path.getsize(f) // R * w / N[k]) * R)
    print(k, sum(os.path.getsize(f) for f in F[k]) // R / 4)
EOP
for k in 0 1; do echo "== live$k $(date +%T)"; nice -n 3 $PY src/mlx_tune2.py $s $D/live$k.json $D/live$k $x 0 40000 0.0005 1 | grep "40000 batches"; done
echo "== grades $(date +%T)"; CORNER=2 src/laygames.sh $m $D/unseen ${=7}
GPU=1 $PY src/ens.py $D/live1/test.bin $s $D/live0.json $D/live1.json; GPU=1 $PY src/ens.py $D/live0/test.bin $s $D/live0.json $D/live1.json
$PY src/score.py $D/unseen $D/live0.json $D/live1.json $s; date +%T
