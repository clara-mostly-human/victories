cd /Users/me/Projects/victris/accel; for n in $@; do while ! grep -q "games at" out/m/$n.txt 2>/dev/null; do sleep 2; done; tail -1 out/m/$n.txt; done; date +%T
