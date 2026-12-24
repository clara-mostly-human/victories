#!/bin/zsh
# pf.sh NAME BIN SECONDS TICKS [args]: s7k.sh when the GPU is free, by kernel (one batch in 8 alone)
cd /Users/me/Projects/victris/race; export VLAST_PROF=${PROF:-8}; exec ./s7k.sh "$@"
