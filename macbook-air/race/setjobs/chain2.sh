#!/bin/zsh
# the files after 51: 52 first, one after another
cd ${0:A:h}; while pgrep -f "work.py in/q51.q" > /dev/null; do sleep 2; done
for q in q52 q50 q49 q48 q47b; do [ -e stop ] && break; python3 -I work.py in/$q.q 10 > $q.log 2>&1; done
