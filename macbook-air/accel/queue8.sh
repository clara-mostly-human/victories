#!/bin/zsh
cd /Users/me/Projects/victris/accel
export LOOSE=1
set -e
while pgrep -f "^/bin/zsh ./queue7.sh" >/dev/null; do sleep 0.5; done
./polite.sh tiny ./src/tiny.sh
./polite.sh live1 ./src/live1.sh
