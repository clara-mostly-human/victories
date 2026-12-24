# wait6.sh SECONDS: where all checks stand when the time is up, or when the real program's four games are over
cd /Users/me/Projects/victris/split/join
end=$(( $(date +%s) + $1 )); b=0
while [ $(date +%s) -lt $end ]; do
  if [ $b = 0 ] && grep -q "BUILD exit 0" build5.txt 2>/dev/null; then b=1; cp target5/release/arena games/arena-same-base; nohup zsh games/same5.sh > /dev/null 2>&1 & fi
  grep -q EST games/rc5-st18t-84.txt && break
  sleep 5
done
date
echo "whole games:"; cut -c1-240 games/rc5-st18t-84.txt
echo "late rule/v18: $(grep -c '"side":"a"' games/rc5-st18t-84.err) $(grep -c '"side":"b"' games/rc5-st18t-84.err)"; for s in a b; do echo $s $(grep "duel-$s" games/rc5-st18t-84.log | sort -n | tail -1); done
echo "same: $(cat games/same/done 2>/dev/null)"; for f in games/same/base/*; do cmp -s $f games/same/new/${f:t} && echo "same ${f:t}" || echo "OTHER ${f:t}"; done
echo "tests:"; grep -h "test result\|FAILED\|panicked\|^error\|TEST exit" test4.txt test4b.txt 2>/dev/null | tail -40 | cut -c1-120
