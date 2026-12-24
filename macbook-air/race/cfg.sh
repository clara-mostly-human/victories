#!/bin/zsh
# cfg.sh BIN TICKS "POSITIONS" VEILS/COLS/TRIES ..: each position with each setting, one line each
B=$1; T=$2; P=$3; shift 3; export MOST=${MOST:-120} NODES=${NODES:-0.4}
for c in $@; do for k in ${=P}; do echo "$c $(WAVE_VEILS=${c%%/*} WAVE_COLS=${${c#*/}%/*} TRIES=${c##*/} ./try.sh $B $T $k)"; done; done
