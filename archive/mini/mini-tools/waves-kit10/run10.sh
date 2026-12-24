#!/bin/sh
S=/private/tmp/claude-501/s/780094771699/scratchpad; K=$S/waves-kit10; W=/Volumes/Projects/victris-waves; cd $K
CARGO_BUILD_JOBS=4 taskpolicy -b nice -n 20 sh $K/mini-check-10.sh $W build > build.out 2>&1; r=$?; date -u +"%T build exit $r"; [ $r = 0 ] || exit 1
perl -e 'alarm 420; exec @ARGV' sh $K/mini-check-10.sh $W check > check.out 2>&1; date -u +"%T check exit $?"; cat check.out
[ "$(grep -c '^0 wrong' mini-check-10.txt)" -ge 2 ] || { echo "check is not clean, stopping"; exit 1; }
python3 -I $S/bothidle.py 900
date -u +"%T notes begins"
perl -e 'alarm 420; exec @ARGV' sh $K/mini-check-10.sh $W notes > notes.out 2>&1; date -u +"%T notes exit $?"; cat notes.out
python3 -I $S/bothidle.py 0
