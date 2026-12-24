# slow.sh PROGRAM BOOK: a pair of whole games of the real program, with every move over 520 ms noted (side, tick, load)
cd /Users/me/Projects/victris/split/join/games
VICTRIS_SIM=/Users/me/Projects/victris/split/join/w2/sim/arena-sim.mjs node duel-slow.mjs --a ../rel/$1 --a-playbooks $2.book.json --b ../rel/$1 --b-playbooks v11.book.json --games 2 --workers 1 --seed 78 --max-load 99 > slow-$2.txt 2> slow-$2.err
