#!/bin/zsh
# make.sh SRC OUT: the search's Metal source with wave.h and my kernels, as one file
s=$1; { cat $s/head.metal; for d in "H1 512" "H2 256" "OUT 72" "NV 4096" "ROWS 700" "KNOWN 16384" "SALT 1" "NAMES 0" "SIDE 0" "LEN 0"; do echo "#define $d"; done
cat $s/gs.h $s/net.metal $s/tree.h $s/lists.metal $s/lanes.h glue.metal $s/wave.h kernels.metal; } > $2
