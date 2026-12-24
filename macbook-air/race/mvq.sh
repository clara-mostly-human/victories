#!/bin/zsh
# mvq.sh [ARGS]: the quickest of 300 single ticks and a check, while what I have on the GPU for a list stands still
cd ~/Projects/victris/movement/field-marshal
export MOVE_METAL=$PWD/crates/movegpu/src/move.metal
P=($(pgrep -f "runs/sp_out[0-9]*.in" | xargs -I{} sh -c 'ps -o pid=,comm= -p {}' | grep bin/fed | awk '{print $1}')); [ -n "$P" ] && kill -STOP $P
target/release/movegpu columns-21 --ticks ${T:-300} --check 0 --again 1 $@ | grep "one by one\|one go"; target/release/movegpu columns-21 --ticks 12 --check 20000 --again 0 $@ | grep "wrong" | tail -1
[ -n "$P" ] && kill -CONT $P
