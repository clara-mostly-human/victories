cd /Users/me/Projects/victris/split/join/games
end=$(( $(date +%s) + 420 )); u=0
while [ $(date +%s) -lt $end ]; do
  if [ $u = 0 ] && grep -q EST rc5-st18t-84.txt; then u=1; nohup zsh up5.sh marshal-t st18t st18 > /dev/null 2>&1 & fi
  [ -e up5.done ] && break
  sleep 3
done
date; cut -c1-240 rc5-st18t-84.txt
for s in a b; do echo $s late $(grep -c "\"side\":\"$s\"" rc5-st18t-84.err) over600 $(grep "\"side\":\"$s\"" rc5-st18t-84.err | grep -c '"slow":[6-9]\|"slow":1') memory $(grep "duel-$s" rc5-st18t-84.log | sort -n | tail -1); done
for n in 1 2 3 4; do echo "start $n"; cut -c1-100 up5-st18t-$n.err 2>/dev/null; done
grep -h "test result\|FAILED\|panicked\|^error\|TEST exit" ../test4.txt ../test4b.txt 2>/dev/null | tail -40 | cut -c1-120
