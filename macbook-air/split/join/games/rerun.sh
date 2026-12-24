# rerun.sh LIST REPLAY BOOKS: the books on the turns of LIST, once the tool is built
cd /Users/me/Projects/victris/split/join
while ! tail -1 bw15.txt | grep -q "Finished\|^error"; do sleep 1; done
cp target2/release/hiddenworth games/hiddenworth17; cd games
VICTRIS_STORE_BITS=21 perl -e 'alarm 60; exec @ARGV' ./hiddenworth17 $3 rerun.$(date +%s).jsonl $2 --at $1 --unseen 0 > rerun.log 2>&1
