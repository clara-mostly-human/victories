#!/bin/bash
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
cd $S/live/v10-run
for p in gpu lost "games arena-21" "games columns-21" "games pillars-21"; do sh gpu-search/v10-check.sh $S/live/src5 $p; echo "PART ENDED: $p"; done
echo "$(date +%T) ALL ENDED"
