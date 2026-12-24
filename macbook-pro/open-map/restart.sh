#!/bin/zsh
# after the run under way: start the fill again with runs of $1 lines
cd "$(dirname "$0")"
while pgrep -f '/bin/zsh ./fill.sh' > /dev/null; do sleep 2; done
rm -f stop
nohup ./fill.sh $1 >> fill.out 2>&1 &
