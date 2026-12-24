#!/bin/zsh
cd /Users/me/Projects/victris/accel; D=dump:/Users/me/Projects/victris/race/wavedump:out/take/k5
for m in ${=MS:-GOES=3,HALT=13 GOES=3,HALT=14 GOES=3,HALT=99}; do echo "== $m"; MACROS=$m PARTS=1 REPS=2 T=$D src/w5.sh | grep "wave_mix\|wave_wide\|wave_sure\|error\|from noth" | sed 's/stands there.*new games/new games/;s/dump[^ ]*//' | cut -c1-260; done
