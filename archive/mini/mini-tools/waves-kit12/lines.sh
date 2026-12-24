#!/bin/sh
# build, check, then each of the five ways of "lines" in a free moment of its own; one that a match of a GPU bot ran into is done again (at most 3 times)
S=/private/tmp/claude-501/s/780094771699/scratchpad; K=$S/waves-kit12; W=/Volumes/Projects/victris-waves; export MODELS=$K/ane-of-nets; cd $K
for i in 1 2 3 4; do for try in 1 2 3; do
  D=$K/way$i-$try; mkdir -p $D; cd $D
  python3 -I $S/bothidle.py 1200 > idle.txt; a=$(date +%s)
  perl -e 'alarm 200; exec @ARGV' sh $K/one$i.sh $W lines > out.txt 2>&1; b=$(date +%s)
  python3 -I $S/started.py $a $b > started.txt; echo "$(date -u +%T) way $i try $try: $((b-a)) s, $(cat started.txt); before: $(cut -c1-90 idle.txt)"
  echo $try > $K/way$i.last; grep -q "none" started.txt && ! grep -q True idle.txt && break
done; done
