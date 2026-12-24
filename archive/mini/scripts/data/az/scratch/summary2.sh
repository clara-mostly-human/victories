#!/bin/sh
# summary2.sh [N]: the last N (6) scored generations of each run: wins v live, hp dealt a game
# and power pads a game (learner / live), and the scores against frozen n45 where there are any.
N=${1:-6}
for D in /Volumes/Projects/victris/data/az/scratch-b/columns-b /Volumes/Projects/victris/data/az/scratch-b/pillars-b /Volumes/Projects/victris/data/az/scratch-t/pillars-t /Volumes/Projects/victris/data/az/scratch-c/columns-c /Volumes/Projects/victris/data/az/scratch-pc/pillars-c /Volumes/Projects/victris/data/az/scratch-d/columns-d /Volumes/Projects/victris/data/az/scratch-ap/arena-p /Volumes/Projects/victris/data/az/scratch-ah/arena-h /Volumes/Projects/victris/data/az/scratch-a0/arena-0 /Volumes/Projects/victris/data/az/scratch-pd/pillars-d /Volumes/Projects/victris/data/az/scratch-ar/arena-r /Volumes/Projects/victris/data/az/scratch-ab/arena-b; do
  echo "== $(basename $D)"
  for f in $(ls $D/eval*.txt 2>/dev/null | sed 's/.*eval//; s/\.txt//' | sort -n | tail -$N); do
    e=$D/eval$f.txt
    w=$(sed -n 1p $e | sed 's/.*A scores \([0-9.]*%\).*/\1/')
    dmg() { sed -n "$1p" $e | sed 's/.*ranged \([0-9]*\), frost \([0-9]*\), repulsor \([0-9]*\), slam \([0-9]*\).*/\1 \2 \3 \4/' | awk '{print $1+$2+$3+$4}'; }
    pad() { sed -n "$1p" $e | grep -o 'power pads [0-9.]*' | cut -d' ' -f3; }
    echo "n$f: $w v live | $(sed -n 2p $e | grep -o 'avg [0-9]* ticks') | hp $(dmg 3)/$(dmg 4) | power pads $(pad 3)/$(pad 4) | health pads $(sed -n 3p $e | grep -o 'health pads [0-9.]*' | cut -d' ' -f3)/$(sed -n 4p $e | grep -o 'health pads [0-9.]*' | cut -d' ' -f3) | zone $(sed -n 3p $e | grep -o 'zone taken [0-9]*' | cut -d' ' -f3)/$(sed -n 4p $e | grep -o 'zone taken [0-9]*' | cut -d' ' -f3)"
  done
  sc=$(ls $D/eval*.txt 2>/dev/null | sed 's/.*eval//; s/\.txt//' | sort -n | tail -8)
  list=""; for f in $sc; do list="$list $(sed -n 1p $D/eval$f.txt | sed 's/.*A scores \([0-9.]*\)%.*/\1/')"; done
  [ -n "$list" ] && echo "last 8 v live:$list | mean $(echo $list | awk '{s=0; for(i=1;i<=NF;i++) s+=$i; printf "%.1f", s/NF}')"
  for v in $(ls -d $D/vf* 2>/dev/null | sed 's/.*vf//' | sort -n | tail -3); do
    e=$D/vf$v/eval.txt; [ -s $e ] || continue
    fz=$(grep "^n$v v " $D/vsfrozen.txt 2>/dev/null | head -1 | sed 's/^n[0-9]* v \([^,]*\),.*/\1/')
    echo "n$v v ${fz:-frozen}: $(sed -n 1p $e | sed 's/ | A scores \([0-9.]*%\).*/ \1/') | $(sed -n 2p $e | grep -o 'avg [0-9]* ticks') | shots $(sed -n 3p $e | grep -o 'shots [0-9.]*' | cut -d' ' -f2)/$(sed -n 4p $e | grep -o 'shots [0-9.]*' | cut -d' ' -f2) | zone taken $(sed -n 3p $e | grep -o 'zone taken [0-9]*' | cut -d' ' -f3)/$(sed -n 4p $e | grep -o 'zone taken [0-9]*' | cut -d' ' -f3)"
  done
  # padprobe on the newest net, on a fixed lesson file of the run
  case $(basename $D) in arena-b) az=/Volumes/Projects/victris/data/az/scratch-ap/arena-p/g1.az; map=arena-21 ;; arena-r) az=/Volumes/Projects/victris/data/az/scratch-ap/arena-p/g1.az; map=arena-21 ;; pillars-d) az=/Volumes/Projects/victris/data/az/scratch-b/pillars-b/g10.az; map=pillars-21 ;; arena-0) az=/Volumes/Projects/victris/data/az/scratch-ap/arena-p/g1.az; map=arena-21 ;; arena-h) az=/Volumes/Projects/victris/data/az/scratch-ap/arena-p/g1.az; map=arena-21 ;; arena-p) az=/Volumes/Projects/victris/data/az/scratch-ap/arena-p/g1.az; map=arena-21 ;; columns-d) az=/Volumes/Projects/victris/data/az/scratch-b/columns-b/g10.az; map=columns-21 ;; pillars-c) az=/Volumes/Projects/victris/data/az/scratch-b/pillars-b/g10.az; map=pillars-21 ;; columns-c) az=/Volumes/Projects/victris/data/az/scratch-b/columns-b/g10.az; map=columns-21 ;; columns-roam) az=$D/g1.az; map=columns-21 ;; columns-b) az=$D/g10.az; map=columns-21 ;; pillars-b) az=$D/g10.az; map=pillars-21 ;; pillars-t) az=/Volumes/Projects/victris/data/az/scratch-b/pillars-b/g10.az; map=pillars-21 ;; columns-21) az=$D/g50.az; map=columns-21 ;; *) az=$D/g50.az; map=pillars-21 ;; esac
  net=$(ls $D/n*.json 2>/dev/null | sed 's/.*\/n//; s/\.json//' | grep -E '^[0-9]+$' | sort -n | tail -1)
  [ -s $D/vk.txt ] && sed 's/ (95% interval.*//' $D/vk.txt | tail -3
  echo "pushes: $(tail -1 /Volumes/Projects/victris/data/az/scratch-b/pushvk.log 2>/dev/null)"
  [ -n "$net" ] && echo "newest net: $D/n$net.json sha256 $(shasum -a 256 $D/n$net.json | cut -c1-64)"
  if [ -s "$az" ] && [ -n "$net" ]; then
    echo "padprobe n$net on $(basename $az):"
    /Volumes/Projects/victris/data/az/scratch-roam/bin/padprobe --net $D/n$net.json --az $az --map $map --games 300 2>&1 | tail -7
  fi
done
