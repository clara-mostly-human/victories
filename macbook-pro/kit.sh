#!/bin/zsh
# kit.sh FOLDER OUTPUT: runs FOLDER/run.sh with the self-play and the solver paused, and lets both go on whatever happens
S=/Users/me/Projects/victris/scratch
export RUSTUP_HOME=$S/rustup CARGO_HOME=$S/cargo-home PATH=$S/rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH
go_on() { pkill -CONT -x batchplay; pkill -CONT -x grow3; echo "$(date '+%F %T') both go on" >> $S/kit.state }
trap go_on EXIT
echo "$(date '+%F %T') paused for $1" >> $S/kit.state
pkill -STOP -x batchplay; pkill -STOP -x grow3; sleep 3
cd $1 && ./run.sh > $2 2>&1; echo "exit $?" >> $2
