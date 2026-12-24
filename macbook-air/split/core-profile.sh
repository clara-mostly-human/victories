#!/bin/bash
# What the core that keeps the tree spends its time on, by function: `sample` looks a thousand times a second.
#   core-profile.sh CRATES_FOLDER(field-marshal of the checkout) NETS_FOLDER OUT_FOLDER [WAY]
# Twice 70 seconds: the search as it is, then with the parts of a line as functions of their own (a little slower).
# The machine is best otherwise idle. Send back everything in OUT_FOLDER.
set -e
cd "$1"; nets=$2; out=$3; way=${4:-2k0w2048}
mkdir -p "$out"
pid=
trap '[ -z "$pid" ] || kill $pid 2>/dev/null || true' EXIT
cargo build --release -p victris-gpusearch --example speed 2> "$out/build.txt"
GPUSEARCH_APART=1 cargo build --release -p victris-gpusearch --example speed --target-dir target/apart 2>> "$out/build.txt"
for kind in whole apart; do
    dir=target; [ $kind = whole ] || dir=target/apart
    $dir/release/examples/speed "$nets" 450 100 1200000 28 "$way" > "$out/$kind-speed.txt" 2>&1 &
    pid=$!
    until grep -q "the games played" "$out/$kind-speed.txt"; do kill -0 $pid; sleep 0.2; done
    for map in arena-21 columns-21 pillars-21; do
        sleep 1
        sample $pid 11 1 -file "$out/$kind-$map.txt" > /dev/null 2>&1 || true
        until grep -q "^$map" "$out/$kind-speed.txt"; do kill -0 $pid 2>/dev/null || break; sleep 0.2; done
    done
    wait $pid
    pid=
    cat "$out/$kind-speed.txt"
    for map in arena-21 columns-21 pillars-21; do
        echo "== $kind, $map, top of stack"
        sed -n '/^Sort by top of stack/,/^$/p' "$out/$kind-$map.txt" | head -30
    done
done
