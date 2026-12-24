# wait5.sh SECONDS: until the health-pad mend is on the branch or the time is up, then where everything stands
cd /Users/me/Projects/victris/split/join
end=$(( $(date +%s) + $1 ))
while [ $(date +%s) -lt $end ]; do
  h=$(git ls-remote https://github.com/clara-mostly-human/victories.git refs/heads/claude/since-inputs-tests 2>/dev/null | cut -c1-8)
  [ -n "$h" ] && [ "$h" != "$(cat known-head 2>/dev/null)" ] && { echo "branch is at $h"; break; }
  sleep 20
done
date
echo "whole games:"; cut -c1-230 games/rc5-st17t-*.txt | tail -5
echo "late a/b: $(cat games/rc5-st17t-83.err | grep -c '"side":"a"') $(cat games/rc5-st17t-83.err | grep -c '"side":"b"')"; grep MB games/rc5-st17t-83.log | sort -n | tail -1
echo "hp:"; wc -l games/hpw-*.? ; echo "same: $(cat games/same/done 2>/dev/null)"; ls games/same/new 2>/dev/null
echo "tests:"; grep -h "test result\|FAILED\|TEST exit" test4.txt test4b.txt 2>/dev/null | tail -30 | cut -c1-120
