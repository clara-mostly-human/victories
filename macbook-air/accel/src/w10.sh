cd /Users/me/Projects/victris/accel; T=dump:/Users/me/Projects/victris/race/wavedump:out/take/k5; f() { grep "from noth\|again\|mix \|wide\|tiny \|error" | sed 's/stands made.*new games/new games/;s/^dump[^ ]* //' ; }
D=/Users/me/Projects/victris/race; REPS=2 T="out/take/k6 out/take/k5 dump:$D/wavedump2:out/take/k5" src/w5.sh | grep "from nothing\|error" | sed 's/stands made.*new games/new games/'
for w in WGOES=99 WGOES=0 WGOES=2 WGOES=4 HALT=15 HALT=13 HALT=14; do echo "== wide $w"; PARTS=1 MACROS=$w REPS=2 T=$T src/w5.sh | f | grep -v again; done
echo "== bounds only"; BOUNDS=0 REPS=3 T=$T src/w5.sh | f
echo "== one in 10 whole"; BOUNDS=10 REPS=3 T=$T src/w5.sh | f
echo "== with plans"; mkdir -p out/raw; REPS=2 MACROS=PLANS=1 T="out/take/k6 out/take/k5 dump:$D/wavedump2:out/take/k5 $T" src/w5.sh | f
OUT=out/raw REPS=1 MACROS=PLANS=1 T="dump:$D/wavedump2:out/take/k5" src/w5.sh | grep "from noth" | cut -c1-90
