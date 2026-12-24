#!/bin/bash
S=/Users/me/Projects/victris/scratch; . $S/env.sh; while pgrep -f 'cargo build --release -j 3' > /dev/null || pgrep -f build-speed.sh > /dev/null; do sleep 2; done
cd /Users/me/Projects/victris/repo/field-marshal && CARGO_TARGET_DIR=$S/src-ages-target taskpolicy -b nice -n 19 cargo test --release -j 3 -p victris-gpusearch --no-run; echo "exit $?"
