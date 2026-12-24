# hs2.sh: once the 20 games are over: the hidden turns of ladder games on the GPU, then the four combinations on three cores, piece by piece
cd /Users/me/Projects/victris/split/join/games
export VICTRIS_STORE_BITS=22
while pgrep -f "arena-p --pairs" > /dev/null || [[ ! -e stop ]]; do sleep 2; done
date > hs-main.log
for i in 1 2 3 4; do
  a=$(( (i-1)*8+1 )); b=$(( i*8 ))
  ./hiddenset-b record live12s.json hs-$i.part $(cat hs.list | sed -n "${a},${b}p") 2>> hs-main.log
  mv hs-$i.part hs-$i.jsonl; echo "recorded $i $(wc -l < hs-$i.jsonl) $(date +%T)" >> hs-main.log
done
echo "all recorded" >> hs-main.log
