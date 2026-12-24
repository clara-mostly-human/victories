#!/bin/zsh
# m59.sh NAME BIN SECONDS [args]: race/g59.sh for use inside slot.sh (which holds the GPU's marker, for which g59.sh would wait)
cd /Users/me/Projects/victris/race; n=$1; b=$2; q=$3; shift 3
MILL_LOG=1 T=${T:-k59.ticks} ./k.sh $n $b ${MAX:-5} $q --threads 0 --mills 1 --mill-solves 64 --mill-mem 4000 --mill-listers 2 --mill-qos 9 "$@"
