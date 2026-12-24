cd ~/Projects/victris/race/waiting
until grep -q "done\|ended" three.log; do sleep 1; done; grep -q "a game began" three.log && exit
python3 -I guard.py 120 sh values.sh > values.log 2>&1 || exit
python3 -I guard.py 300 sh moves.sh > moves.log 2>&1 || exit
NEW=$PWD/slow-main python3 -I guard.py 150 sh ../trees-run/core.sh > core.log 2>&1
