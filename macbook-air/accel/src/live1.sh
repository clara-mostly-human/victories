#!/bin/zsh
# lines one search does in a 450 ms move, 10 threads: today's search, and with batches on the GPU or the Neural Engine
cd /Users/me/Projects/victris/accel
B=target/release/batchplay; T=data/w16x8.s1.json; S=data/w128x64.s1.json; L=data/w512x256.s1.json
for n in $T $S $L; do $B live arena-21 $n today 10 450 8; done
$B live arena-21 $L ane 10 450 8 256 48 2 models/w512x256.s1
$B live arena-21 $L ane 10 450 8 512 96 2 models/w512x256.s1
$B live arena-21 $L gpu 10 450 8 256 48 2
$B live arena-21 $L gpu 10 450 8 512 96 2
$B live arena-21 $S ane 10 450 8 256 48 2 models/w128x64.s1
$B live arena-21 $S gpu 10 450 8 256 48 2
