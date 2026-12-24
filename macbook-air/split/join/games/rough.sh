# rough.sh PROGRAM BOOK: a pair of whole games of the real program; side a's connection loses turns, delivers late and says hello again in mid-match
cd /Users/me/Projects/victris/split/join/games
mkdir -p rough-$2
LOGS=/Users/me/Projects/victris/split/join/games/rough-$2 VICTRIS_SIM=/Users/me/Projects/victris/split/join/w2/sim/arena-sim.mjs node duel-rough.mjs --a ../rel/$1 --a-playbooks $2.book.json --b ../rel/$1 --b-playbooks v11.book.json --games 2 --workers 1 --seed 79 --max-load 99 > rough-$2.txt 2> rough-$2.err
