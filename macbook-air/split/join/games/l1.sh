# the score of L1 (B is the solver's side), the solver's answers on hidden turns, lines a move
cd /Users/me/Projects/victris/split/join/games
date; python3 -I both.py L1:B; grep -h "^GAME" out/L1-*.txt | awk '{print $2,$3,$5}' | tr '\n' ';'; echo
python3 -I rounds.py out/L1-*.err
grep -h "^SOLVER" out/L1-*.txt | cut -c1-140
