# between two pairs of the series: one whole game of the real program with v12's live settings, memory and time a move; then the series goes on
cd /Users/me/Projects/victris/split/join/games
touch stop
while pgrep -x arena-p > /dev/null || pgrep -f two4.sh > /dev/null; do sleep 1; done
MAP_FROM=1 zsh relcheck2.sh marshal-o2 live12s 81 2 &
while [[ ! -s rc-live12s-81.txt ]]; do sleep 0.5; done
kill $(pgrep -f "duel-slow.mjs.*live12s.book.json")
mv stop stop.$(date +%H%M%S)
date > memlive.done
zsh two4.sh arena-p 501 505 L1:live12:live12s >> live30.log 2>&1
