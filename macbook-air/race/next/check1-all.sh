cd ~/Projects/victris/race/next
for k in 1 2 3 4 5 6; do python3 -I ../waiting/between.py 170 sh check1.sh > check1.log 2>&1; cat check1.log; grep -q "^ALL" check1.log && break; sleep 5; done
cat checks.txt
