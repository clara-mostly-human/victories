#!/bin/sh
# the same build and check, as they are, for the commits before 2ca9ac9ca, to see where the fault came in
S=/private/tmp/claude-501/s/780094771699/scratchpad; W=/Volumes/Projects/victris-waves-old; export MODELS=$S/waves-kit10/ane-of-nets
for c in ff3b2d5a0 f08b3344e bedc1fc76; do
  K=$S/waves-kit10/$c-asis; mkdir -p $K; cd $K; git -C $W checkout -q -f --detach $c || exit 1
  CARGO_BUILD_JOBS=4 taskpolicy -b nice -n 20 sh $S/waves-kit10/mini-check-10.sh $W build > build.out 2>&1; r=$?; [ $r = 0 ] || { echo "$c build exit $r"; tail -5 build.out; continue; }
  perl -e 'alarm 420; exec @ARGV' sh $S/waves-kit10/mini-check-10.sh $W check > check.out 2>&1
  echo "$(date -u +%T) $c: $(grep -E '^[0-9]+ wrong|exit' check.out | tr '\n' ' ')"
done
