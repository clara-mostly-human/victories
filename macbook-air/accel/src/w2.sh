#!/bin/zsh
cd /Users/me/Projects/victris/accel
for x in "" ",STOP=0" ",STOP=1" ",STOP=2" ",PAIRSX=1024"; do echo "== $x"; X=$x GO=3 T=out/take/k6 src/w1.sh | grep wave; done
