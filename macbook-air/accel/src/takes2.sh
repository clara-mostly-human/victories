#!/bin/zsh
# takes2.sh BIN: saves four rounds of the lists for two-tick games (twos.metal) for replay.m
cd /Users/me/Projects/victris/race; O=/Users/me/Projects/victris/accel/out/take
for i in 1 2 3 4; do mkdir -p $O/w$i; done
VLAST_PROF=3 VLAST_TAKE_OF=61:64:20:24 VLAST_TAKE_SAY=1 VLAST_TAKE=${N:-25:50:$O/w2,60:60:$O/w3,150:20:$O/w4} T=${T:-kdie.ticks} MAX=${M:-5} ../accel/src/m59.sh m5_take2 $1 35 --win 130
