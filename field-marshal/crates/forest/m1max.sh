#!/bin/bash
# Self-play on this Mac's GPU: build, check, measure. Usage: ./m1max.sh build | check | speed | sweep | steps
# Everything it writes is in out/ beside it. Each step but `build` ends within 2 to 6 minutes. It uses the whole GPU and most cores.
set -u
cd "$(dirname "$0")" || exit 1
here=$PWD; mkdir -p out store
src=$here/field-marshal; bin=$src/target/release/ownplay
gb=$(( $(sysctl -n hw.memsize) / 1073741824 ))
# Memory: the GPU's store is taken once and never grows. The program ends itself (exit 3, "ENDED") at `limit` GB, everything counted, and
# when macOS says for 3 seconds that the machine is short of memory, whoever uses it.
if [ $gb -ge 60 ]; then store=12; elif [ $gb -ge 30 ]; then store=3.5; else store=2; fi; store=${STORE:-$store}
limit=${LIMIT:-$(( gb >= 60 ? 24 : gb >= 30 ? 7 : 5 ))}; games=${GAMES:-$(( gb >= 60 ? 768 : gb >= 30 ? 256 : 160 ))}
map=${MAP:-$(cat map 2>/dev/null || echo pillars-21)}
root() { # MAP: a folder as the training's, with its settings of Dec 23
    r=$here/measure/$1; mkdir -p "$r"; echo "$2" > "$r/lines.txt"; echo 50 > "$r/steady.txt"; touch "$r/reach" "$r/whole"
    if [ "$1" != arena-21 ]; then echo 2 > "$r/odds.txt"; echo 1 > "$r/sum_aims.txt"; touch "$r/by_table"; echo 12000 > "$r/mix.txt"; touch "$r/dodge" "$r/dodge_into"; fi
}
root pillars-21 6400; root columns-21 6400; root arena-21 1600
play() { # NAME SECONDS MAP GAMES STORE_GB SLICE more...
    n=$1; s=$2; m=$3; g=$4; st=$5; k=$6; shift 6
    echo "== $n: $m, $g games at once, store $st GB, $k lines at a time, $*"
    "$bin" "$m" "$here/measure/$m" 90 "$g" --games 100000 --first 1 --net "$here/nets/$m.json" --no-store --forest "$st,$k" --memory "$limit" --seconds "$s" "$@" --out "$here/out/$n.own" > "out/$n.txt" 2> "out/$n.log"
    grep -v "^forest,\|threads a group" "out/$n.log" | head -5; grep "^forest," "out/$n.log" | tail -n 2; if grep ENDED "out/$n.log"; then exit 3; fi
}
case ${1:-} in
build)
    { sysctl -n machdep.cpu.brand_string; echo "$gb GB, limit $limit GB, store $store GB, $games games"; sw_vers -productVersion; uptime; } | tee out/machine.txt
    (cd "$src" && cargo build --release -p marshal --bin ownplay && cargo test --release -p victris-forest --no-run) > out/build.log 2>&1
    grep -E "^error|warning: .*GPU|Finished" out/build.log; ls -l "$bin" ;;
check) # the trees on the GPU against the processor's own search, and the leak check
    (cd "$src" && FOREST_NETS=$here/nets cargo test --release -p victris-forest -- --nocapture --test-threads 1) > out/check.log 2>&1
    grep -E "searches|tables|test result|panicked|forest:" out/check.log
    # (both at once: a few games do not fill the GPU)
    for x in a b; do "$bin" "$map" "$here/measure/$map" 90 24 --games 24 --first 1 --lines 400 --net "$here/nets/$map.json" --no-store --forest 1,8 --memory "$limit" $([ $x = b ] && echo --scramble) --out "$here/out/leak-$x.own" > /dev/null 2> "out/leak-$x.log" & done; wait
    cmp out/leak-a.own out/leak-b.own && echo "24 games with all that is hidden made up anew: byte for byte the same" ;;
speed) play speed 240 "$map" "$games" "$store" 8 ;;
steps) play steps 60 "$map" "$games" "$store" 8 --time 20 ;;
sweep) # (the games at once of run.sh, and more of them; then the time of each step, beside another queue and alone)
    play g256 60 "$map" "$games" "$store" 8
    play g320 60 "$map" $(( games * 5 / 4 )) "$store" 8
    FOREST_SAY=1 play g256steps 40 "$map" "$games" "$store" 8 --time 20; grep "threads a group" out/g256steps.log
    play s1steps 40 "$map" "$games" "$store" 8 --streams 1 --time 20 ;;
*) sed -n 2,3p "$0" ;;
esac
