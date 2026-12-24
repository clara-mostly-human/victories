# the series ends after the pair that brings it to 20 games
cd /Users/me/Projects/victris/split/join/games
while [[ ! -e out/L1-columns-21-504.txt ]]; do sleep 2; done
touch stop
