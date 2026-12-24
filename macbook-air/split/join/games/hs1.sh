# hs1.sh: one ladder game's hidden turns, to try the tool
cd /Users/me/Projects/victris/split/join/games
export VICTRIS_STORE_BITS=22
nice -n 5 ./hiddenset-a record live12s.json hs-try.jsonl ../corpus/lad2/g6228211_32561cad.jsonl 2> hs-try.log
echo done >> hs-try.log
