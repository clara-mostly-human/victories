#!/bin/zsh
# twos_bench.sh SRC_DIR OUT: the .metal files of SRC_DIR into OUT, with the list of kernels that make the shots of two-tick games
mkdir -p $2; cp $1/*.metal $2/
cat > $2/run.txt <<E
@7 86
@8 82
@12 83
@14 85
twos_want 1
twos_need $((0xFF000000 + 4*69))
twos_groups 1
@13 84
twos_shots $((0xFF000000 + 4*35))
E
