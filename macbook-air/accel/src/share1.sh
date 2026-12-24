#!/bin/zsh
cd /Users/me/Projects/victris/accel
A=(arena-21 data/w128x64.s1.json data/w512x256.s1.json models/w512x256.s1 450)
echo "five at once"; target/release/batchplay share $A 4 5 today big own,5,1024 own,0,512 own,3,1024 pool,2,0,1024 pool,0,2,1024 pool,1,1,1024 pool,2,2,1024 pool,2,2,512
echo "one"; target/release/batchplay share $A 6 1 today pool,2,0,1024 pool,2,2,1024
