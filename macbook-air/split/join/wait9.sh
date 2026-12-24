# wait9.sh SECONDS: until the time is up or the tests are over: score, late moves, tests
cd /Users/me/Projects/victris/split/join
end=$(( $(date +%s) + $1 )); t0=$(grep -c "TEST exit" test4b.txt 2>/dev/null)
while [ $(date +%s) -lt $end ]; do [ "$(grep -c 'TEST exit' test4b.txt 2>/dev/null)" != "$t0" ] && break; sleep 5; done
date; python3 -I l3.py; grep -h "guess" games/out/L3-*.txt | grep times | tail -4 | cut -c1-150
ps -Ao etime,command | grep "arena-t --pairs" | grep -v grep | cut -c1-90
echo "tests: $(cat test4.txt test4b.txt 2>/dev/null | grep 'test result' | awk '{p+=$4; f+=$6} END {print p" passed, "f" failed"}')"; grep -h "FAILED\|panicked\|^error\|TEST exit" test4.txt test4b.txt 2>/dev/null; tail -1 test4.txt | cut -c1-120
