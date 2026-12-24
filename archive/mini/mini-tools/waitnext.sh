G=/private/tmp/claude-501/s/780094771699/scratchpad/gpuceil
n0=$(grep -c "FINISHED" $G/gaps9.log)
for i in $(seq 1 1400); do [ $(grep -c "FINISHED" $G/gaps9.log) -gt $n0 ] && break; grep -q "queue empty\|gave up\|HOLD-END" $G/gaps9.log && break; pgrep -f gaps9.py >/dev/null || break; sleep 5; done
tail -4 $G/gaps9.log
name=$(grep FINISHED $G/gaps9.log | tail -1 | awk '{print $3}')
[ -n "$name" ] && grep -vE "^ +[0-9]+:|^ +at " $G/$name.txt | head -60
