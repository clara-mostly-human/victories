#!/bin/zsh
# quiet.sh FROM TO: between two clock times (HH:MM:SS) my own GPU programs stand still, then go on
cd /Users/me/Projects/victris/accel
mine() { pgrep -f "^bin/lessons6 lessons|src/mlx_tune2.py|src/rank.py|src/valq.py" ; }
w() { local s=$(( $(date -j -f %H:%M:%S $1 +%s) - $(date +%s) )); [ $s -gt 0 ] && sleep $s; }
w $1; P=($(mine)); touch out/quiet.on; for p in $P; do kill -STOP $p; done; echo "$(date +%T) stopped $P"
w $2; for p in $P; do kill -CONT $p; done; rm -f out/quiet.on; echo "$(date +%T) going on"
