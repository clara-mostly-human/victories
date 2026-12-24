#!/bin/bash
# where the core's time goes in the newest search (the author's core-profile.sh, builds and all), 761c5db66, 8 together, 12 hand-overs ahead, nothing beside
S=/Users/me/Projects/victris/scratch; O=$S/live/core-profile-761c5db6-m1max
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
mkdir -p $O; GPUSEARCH_AHEAD=12 $S/live/core-profile.sh $S/live/src37/field-marshal $S/live/nets $O 2k0w2048n512t8h128 > $O/printed.txt 2>&1; echo "exit $?" >> $O/printed.txt
cd $S/live && rm -f core-profile-761c5db6-m1max.zip && zip -q -r core-profile-761c5db6-m1max.zip core-profile-761c5db6-m1max
