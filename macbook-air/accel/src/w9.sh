cd /Users/me/Projects/victris/accel; T=dump:/Users/me/Projects/victris/race/wavedump:out/take/k5; f() { grep "from noth\|again\|mix \|wide\|tiny \|error" | sed 's/stands made.*new games/new games/;s/^dump[^ ]* //' ; }
for w in 0 1 2 4; do echo "== wide goes $w"; PARTS=1 MACROS=WGOES=$w REPS=2 T=$T src/w5.sh | f | grep -v again; done
echo "== bounds only"; BOUNDS=0 REPS=3 MACROS=WGOES=0 T=$T src/w5.sh | f
echo "== one in 10 whole"; BOUNDS=10 REPS=3 MACROS=WGOES=0 T=$T src/w5.sh | f
