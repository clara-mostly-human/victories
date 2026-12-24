#!/bin/bash
# the author's equal-time games with a real clock (gpu-search/v12/match.sh, 39a66fac5), 450 ms a move, one game at a time, nothing beside: 6 games (each map twice) for the seed given
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
until grep -q '^exit' $S/build32.log; do sleep 1; done
bash $S/live/v12-run/gpu-search/v12/match.sh $S/live/src32 $S/live/nets-v12 $S/live/v12-run/out 1 $1 > $S/live/v12-run/printed-seed$1.txt 2>&1
