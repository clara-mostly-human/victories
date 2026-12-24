#!/bin/sh
# duel.sh SETTING_A SETTING_B PAIRS FIRST_PAIR : whole games, the same network, on every core. A line a pair as it ends.
# SETTING: LINES,FLIGHT[,LOSS[,HOPE[,SHAKE]]], FLIGHT 0 = one line at a time. For example: duel.sh 20000,107 20000,0 100 5000
cd "$(dirname "$0")"; mkdir -p out
./engine/target/release/examples/duel arena-21 w128x64.s1.json $3 $(getconf _NPROCESSORS_ONLN) $4 $1 $2 | tee out/duel-$1-v-$2-$4.txt
