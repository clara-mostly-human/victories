#!/bin/zsh
# g59.sh NAME BIN SECONDS [args]: the GPU alone on k59.ticks (every 4th of the 252 the CPU solver finished at 5 ticks)
# (an option given twice counts as it stands first, so the args here come before the usual ones)
cd /Users/me/Projects/victris/race; n=$1; b=$2; q=$3; shift 3
# (not beside another thread's timing)
while [ -e ../split/gpu-in-use ]; do sleep 1; done
MILL_LOG=1 T=${T:-k59.ticks} ./k.sh $n $b ${MAX:-5} $q "$@" --threads 0 --mills 1 --mill-solves 64 --mill-mem 4000 --mill-listers 2 --mill-qos ${QOS:-17}
