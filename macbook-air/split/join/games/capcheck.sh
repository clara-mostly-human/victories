# a minute and a half of a real-program game with a cap of 0.8 MB on what is saved
cd /Users/me/Projects/victris/split/join/games
MAP_FROM=1 zsh relcheck.sh marshal-o2 rel2 80 2 &
sleep 85
kill $(pgrep -f "duel-slow.mjs.*rel2.book.json")
date > cap.done
