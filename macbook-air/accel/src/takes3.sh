#!/bin/zsh
# takes3.sh LETTER BIN: big rounds, of the 59 positions
O=/Users/me/Projects/victris/accel/out/take; mkdir -p $O/${1}{5,6,7}
VLAST_PROF=3 VLAST_TAKE_SAY=1 VLAST_TAKE=6000:5:$O/${1}5,6000:40:$O/${1}6,12000:3:$O/${1}7 T=k59.ticks MAX=4 /Users/me/Projects/victris/accel/src/m59.sh m5_takeb $2 30 --win 130
