cd ~/Projects/victris/race/next
for k in 1 2 3 4 5 6; do python3 -I ../waiting/between.py 170 sh check2.sh > check2.log 2>&1; cat check2.log; grep -q "^ALL" check2.log && break; sleep 5; done
cat checks.txt
