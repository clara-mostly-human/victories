# wait10.sh SECONDS: the score when the time is up
sleep $1; date; python3 -I /Users/me/Projects/victris/split/join/l3.py
ps -Ao etime,command | grep "arena-t --pairs" | grep -v grep | cut -c1-90; ls /Users/me/Projects/victris/race/gpu-long-run 2>/dev/null
