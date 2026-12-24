#!/bin/sh
# mini-check-10's build and check for two older commits: as they are (the waves' tree alone), then with f22275cd4's one line (both trees against each other)
S=/private/tmp/claude-501/s/780094771699/scratchpad; W=/Volumes/Projects/victris-waves-old
for c in 2ca9ac9ca a8b8f13b1; do
  for how in asis both; do
    K=$S/waves-kit10/$c-$how; mkdir -p $K; cd $K; export MODELS=$S/waves-kit10/ane-of-nets
    git -C $W checkout -q -f --detach $c || exit 1
    [ $how = both ] && { git -C $W apply $S/waves-kit10/agree.patch || exit 1; }
    CARGO_BUILD_JOBS=4 taskpolicy -b nice -n 20 sh $S/waves-kit10/mini-check-10.sh $W build > build.out 2>&1; r=$?; [ $r = 0 ] || { echo "$c $how build exit $r"; tail -5 build.out; exit 1; }
    perl -e 'alarm 420; exec @ARGV' sh $S/waves-kit10/mini-check-10.sh $W check > check.out 2>&1
    echo "$(date -u +%T) $c $how: $(tr '\n' ' ' < check.out)"
  done
done
