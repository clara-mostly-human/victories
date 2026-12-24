# hs4.sh: the same ladder games with five times the search's time, about the lines of the mini, then the settings of $1 on them
cd /Users/me/Projects/victris/split/join/games
export VICTRIS_STORE_BITS=22
while ! grep -q "all recorded" hs-main.log; do sleep 1; done
date > hm-main.log
for i in 1 2 3 4; do
  a=$(( (i-1)*5+1 )); b=$(( i*5 ))
  ./hiddenset-c record live12s.json hm-$i.part $(cat hs.list | sed -n "${a},${b}p") --times 5 2>> hm-main.log
  mv hm-$i.part hm-$i.jsonl; echo "recorded $i $(wc -l < hm-$i.jsonl) $(date +%T)" >> hm-main.log
done
echo "all recorded" >> hm-main.log
