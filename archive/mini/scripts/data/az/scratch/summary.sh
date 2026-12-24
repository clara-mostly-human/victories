#!/bin/sh
# summary.sh: per map, each scored generation: wins v live and hp dealt a game by each side
# (ranged + frost + repulsor + slam, lines 3-4 of eval<g>.txt). Scores made before
# 2026-12-14 23:46Z had no opening draw (the old definition, see zyoe7q 34a065e) and are marked "old".
H=${AZ:-/Volumes/Projects/victris/data/az/scratch}
CUT=$(date -j -u -f "%Y-%m-%dT%H:%M:%SZ" 2026-12-14T23:46:00Z +%s)
for m in columns-21 pillars-21; do
  echo "== $m"
  for f in $(ls $H/$m/eval*.txt 2>/dev/null | sed 's/.*eval//; s/\.txt//' | sort -n); do
    e=$H/$m/eval$f.txt
    w=$(sed -n 1p $e | sed 's/ | A scores \([0-9.]*%\).*/ \1/; s/ - draws [0-9]* of [0-9]* games//')
    dmg() { sed -n "$1p" $e | sed 's/.*ranged \([0-9]*\), frost \([0-9]*\), repulsor \([0-9]*\), slam \([0-9]*\).*/\1 \2 \3 \4/' | awk '{print $1+$2+$3+$4}'; }
    t=$(stat -f %m $e)
    tag=""; [ "$t" -lt "$CUT" ] && tag=" (old)"
    echo "n$f: $w | hp dealt a game: learner $(dmg 3), live $(dmg 4)$tag"
  done
done
