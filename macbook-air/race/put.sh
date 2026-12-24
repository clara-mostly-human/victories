#!/bin/zsh
# put.sh BUILDLOG: the newest build in place (never written over: macOS stops a program whose file changes)
grep -q "EXIT 0" $1 || { echo "no build"; exit 1; }
cd /Users/me/Projects/victris/race; rm -f bin/fed/grow3-mill; cp ../air-gpu/field-marshal/target-gpu/release/grow3 bin/fed/grow3-mill
