# today's core loop against the new one, live networks, one core, no GPU; the program of the mended commit (NEW: its folder, built beforehand)
T=$HOME/Projects/victris/race; X=${NEW:-$T/next-build}/field-marshal/target/release/examples/core; [ -x $X ] || { echo "no $X"; exit 1; }
$X $T/trees-build/data/scout-nets/isolation-c220-p200-a70 700 4 > $T/trees-run/core-air-mended.txt 2>&1; echo "exit $?" | tee -a $T/trees-run/core-air-mended.txt
