#!/bin/sh
# two copies of v11's search at the same time, as two bots would run them
N=/Volumes/Projects/victris/data/scout-nets/big-gpu-v11d; B=/Volumes/Projects/victris-waves/field-marshal/target/release/examples/speed; T=$(mktemp -d /private/tmp/claude-501/s/780094771699/scratchpad/pair.XXXX)
trap 'kill $a $b 2>/dev/null' TERM
$B $N 450 100 1200000 6 2w2048n512 > $T/a 2>&1 & a=$!
$B $N 450 100 1200000 6 2w2048n512 > $T/b 2>&1 & b=$!
wait $a; ea=$?; wait $b; eb=$?; echo "exits $ea $eb"; sed 's/^/A /' $T/a; sed 's/^/B /' $T/b
