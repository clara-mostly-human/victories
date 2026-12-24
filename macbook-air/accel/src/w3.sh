#!/bin/zsh
cd /Users/me/Projects/victris/accel
for x in ",HALT=11" ",HALT=12" ",HALT=99"; do echo "== $x"; X=$x GO=3 src/w1.sh | grep "wave of" | cut -c1-60; done
