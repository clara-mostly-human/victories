#!/bin/sh
# build, check, then each of the five ways of "lines" in a free moment of its own; one that a match of a GPU bot ran into is done again (at most 3 times)
S=/private/tmp/claude-501/s/780094771699/scratchpad; K=$S/waves-kit12; W=/Volumes/Projects/victris-waves; export MODELS=$K/ane-of-nets; cd $K
CARGO_BUILD_JOBS=4 taskpolicy -b nice -n 20 sh $K/mini-check-12.sh $W build > build.out 2>&1; r=$?; date -u +"%T build exit $r"; [ $r = 0 ] || exit 1
for n in 1 2 3; do mkdir -p $K/check$n; cd $K/check$n; perl -e 'alarm 420; exec @ARGV' sh $K/mini-check-12.sh $W check > check.out 2>&1; echo "$(date -u +%T) check $n: $(tr '\n' ' ' < check.out)"; done
