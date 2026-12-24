# the score of L2 (B is the solver's side), the solver's answers on hidden turns, lines a move
cd /Users/me/Projects/victris/split/join/games
date; python3 -I both.py L2:B; grep -h "^GAME" out/L2-*.txt | awk '{print $2,$3,$5}' | tr '\n' ';'; echo
python3 -I rounds.py out/L2-*.err
grep -h "^SOLVER" out/L2-*.txt | cut -c1-140
