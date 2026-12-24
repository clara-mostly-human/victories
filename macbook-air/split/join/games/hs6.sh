# hs6.sh: after the running pair: twelve more ladder games' hidden turns at five times the search's time, weighed piece by piece, then the L2 games go on
cd /Users/me/Projects/victris/split/join/games
export VICTRIS_STORE_BITS=22
while pgrep -f "arena-q --pairs" > /dev/null || pgrep -f "zsh roundL2.sh" > /dev/null; do sleep 1; done
date > hb-main.log
for i in 1 2 3 4; do
  a=$(( (i-1)*3+6 )); b=$(( i*3+5 ))
  ./hiddenset-g record live12s.json hb-$i.part $(cat hs.list | sed -n "${a},${b}p") --times 5 2>> hb-main.log
  mv hb-$i.part hb-$i.jsonl; echo "recorded $i $(wc -l < hb-$i.jsonl) $(date +%T)" >> hb-main.log
done
echo "all recorded" >> hb-main.log
mv stop stop.$(date +%H%M%S)
export GUIDE_ROUND=1
export MAPS="columns-21 pillars-21"
zsh two5.sh arena-q 511 518 L2:live12:live12t >> liveL2.log 2>&1
