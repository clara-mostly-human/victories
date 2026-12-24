#!/bin/zsh
# takes.sh LETTER BIN: saves four rounds of the test position for replay.m
cd /Users/me/Projects/victris/race; O=/Users/me/Projects/victris/accel/out/take
VLAST_PROF=3 VLAST_TAKE=200:60:$O/${1}1,200:60:$O/${1}2,200:60:$O/${1}3,1000:10:$O/${1}4 T=oneA.ticks MAX=5 ../accel/src/m59.sh m5_take$1 $2 30 --mill-mem 700
