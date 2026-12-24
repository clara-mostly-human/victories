#!/bin/sh
# waits for a moment without a scout's songbird game, then checks the new network on the GPU: its values, and moves of 450 ms
S=/private/tmp/claude-501/s/780094771699/scratchpad; W=/Volumes/Projects/victris-waves/field-marshal; N=/Volumes/Projects/victris/data/scout-nets/isolation-c220-p200
python3 -I $S/quiet2.py; cd $W/crates/gpusearch; date -u +"%T values"
GPUSEARCH_NETS=$N $W/target/release/deps/metal-ff9ffb740a22f299 --nocapture 2>&1 | cut -c1-300; date -u +"%T time"
$W/target/release/examples/speed $N 450 100 800000 8 2k1w2048n512 2>&1 | grep "lines a move" | cut -c1-260; date -u +"%T done"
