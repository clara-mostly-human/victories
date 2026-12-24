cd ~/Projects/victris/race/waiting
until grep -q "pillars-21 44 g1600000f512t8\|done\|ended" swap.log; do sleep 0.5; done
grep -q "a game began" swap.log && exit; pkill -TERM -f "sh swap.sh"; pkill -TERM -f "examples/compareswap look"; sleep 1
exec python3 -I guard.py 260 sh lean.sh > lean.log 2>&1
