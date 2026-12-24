#!/bin/zsh
# make2.sh SRC OUT: the search's Metal source as ocean.rs puts it together, networks 512x256
s=$1; { cat $s/head.metal; for d in "H1 512" "H2 256" "OUT 72" "NV 16384" "ROWS 700" "KNOWN 1" "SALT 1" "NAMES 0" "SIDE 0" "WAVE_BITS 13" "ITEM_BITS 12"; do echo "#define $d"; done
for f in gs.h net.metal tree.h lists.metal sea.metal lanes.h wave.h wave.metal; do cat $s/$f; echo; done; } > $2
