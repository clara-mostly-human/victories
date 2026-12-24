cd /Users/me/Projects/victris/split/join
end=$(( $(date +%s) + $1 )); b=0; [ -e games/same/done ] && b=1
while [ $(date +%s) -lt $end ]; do
  if [ $b = 0 ] && grep -q "BUILD exit 0" build5.txt 2>/dev/null; then b=1; cp target5/release/arena games/arena-same-base; cmp target4/release/marshal rel/marshal-t && echo "same program"; nohup zsh games/same5.sh > /dev/null 2>&1 & fi
  [ -e games/th.done ] && [ -e games/same/done ] && break
  sleep 3
done
date; zsh games/cmp5.sh; for m in columns-21 pillars-21; do echo "== $m"; grep -h "lines$\|SOLVER" games/th-$m.txt 2>/dev/null | cut -c1-170; grep -h over games/th-$m.err 2>/dev/null | cut -c1-110 | head -8; done
grep -h "test result\|FAILED\|panicked\|^error\|TEST exit" test4.txt test4b.txt 2>/dev/null | grep -v " 0 passed" | tail -40 | cut -c1-120
