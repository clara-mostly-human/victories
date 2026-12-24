#!/bin/bash
# The speed trial of many trees on the clean search's core loop, on a Mac's GPU: ./pool.sh CHECKOUT/field-marshal NETS_FOLDER. Two minutes. Needs the GPU to itself.
cd "$1" || exit 1
P=target/release/examples/pool
go() { echo "== CORNER=$1 SIDE=$2, threads, trees each, lines, seconds, batch, out: ${*:3}"; CORNER=$1 GPUSEARCH_SIDE=$2 "$P" "$N" pillars-21 "${@:3}" 2>&1 | grep -v "ready after" | cut -c1-300; }
N=$2
go 63 0  1 512 5000 8 2048 2
go 63 0  2 256 5000 8 1024 2
go 63 1  2 256 5000 8 1024 2
go 63 0  2 256 5000 8 2048 1
go 63 0  3 170 5000 8 1024 2
go 63 0  4 128 5000 8 1024 1
go 0  0  2 256 5000 8 1024 2
