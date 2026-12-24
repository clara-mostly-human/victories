#!/bin/sh
# duel.sh LINES FLIGHT PAIRS FIRST_PAIR : does batching make the search choose worse? The same small network and the
# same lines a move on both sides: batched with FLIGHT lines under way against today's one at a time. Every core.
cd "$(dirname "$0")"
(cd play && RUSTFLAGS="-C target-cpu=native" cargo build --release) || exit 1
./play/target/release/batchplay duel arena-21 w128x64.s1.json ${1:-20000} ${2:-73} w128x64.s1.json ${1:-20000} 0 ${3:-50} $(getconf _NPROCESSORS_ONLN) ${4:-0} 2> games-duel.log
