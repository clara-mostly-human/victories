#!/bin/zsh
# quiet.sh COMMAND: runs it while what I have on the GPU for a list stands still
P=($(pgrep -f "runs/sp_out[0-9]*.in" | xargs -I{} sh -c 'ps -o pid=,comm= -p {}' | grep bin/fed | awk '{print $1}')); [ -n "$P" ] && kill -STOP $P
"$@"
[ -n "$P" ] && kill -CONT $P
