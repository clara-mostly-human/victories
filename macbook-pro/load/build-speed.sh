#!/bin/bash
S=/Users/me/Projects/victris/scratch; . $S/env.sh; while pgrep -f 'cargo build --release -j 3' > /dev/null; do sleep 2; done
cd $S/src-net/field-marshal && taskpolicy -b nice -n 19 cargo build --release -j 3 -p victris-gpusearch --example speed && cp target/release/examples/speed $S/load/speed-deep; echo "exit $?"
