#!/bin/sh
# run.sh PAIRS LINES_BIG LINES_SMALL FIRST_PAIR : 512x256 against 128x64 at fixed lines a move, on every core
cd "$(dirname "$0")"
(cd play && RUSTFLAGS="-C target-cpu=native" cargo build --release) || exit 1
AT_ONCE=${AT_ONCE:-6} ./play/target/release/batchplay match arena-21 w512x256.s1.json w128x64.s1.json ${1:-100} $(getconf _NPROCESSORS_ONLN) ${2:-2000} ${3:-2690} ${4:-0} 2> games.log
