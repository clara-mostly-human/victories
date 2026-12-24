#!/bin/sh
# bedc1fc76 with both trees compared, then the notes for f22275cd4 once more with nothing of mine beside them
S=/private/tmp/claude-501/s/780094771699/scratchpad; W=/Volumes/Projects/victris-waves-old; export MODELS=$S/waves-kit10/ane-of-nets
while pgrep -f 'release/examples/joint' >/dev/null; do sleep 1; done
K=$S/waves-kit10/bedc1fc76-both; mkdir -p $K; cd $K; git -C $W checkout -q -f --detach bedc1fc76 && git -C $W apply $S/waves-kit10/agree.patch || echo "patch does not fit"
if git -C $W diff --quiet; then :; else
CARGO_BUILD_JOBS=4 taskpolicy -b nice -n 20 sh $S/waves-kit10/mini-check-10.sh $W build > build.out 2>&1; r=$?; [ $r = 0 ] || { echo "build exit $r"; tail -5 build.out; }
[ $r = 0 ] && { perl -e 'alarm 420; exec @ARGV' sh $S/waves-kit10/mini-check-10.sh $W check > check.out 2>&1; echo "$(date -u +%T) bedc1fc76 both: $(grep -E '^[0-9]+ wrong|exit' check.out | tr '\n' ' ')"; }
fi
K=$S/waves-kit10/notes2; mkdir -p $K; cd $K
python3 -I $S/bothidle.py 1500; date -u +"%T notes begins"
perl -e 'alarm 420; exec @ARGV' sh $S/waves-kit10/mini-check-10.sh /Volumes/Projects/victris-waves notes > notes.out 2>&1; date -u +"%T notes exit $?"; cat notes.out; python3 -I $S/bothidle.py 0
