#!/bin/zsh
# one thread, as the live bots search: alone, then five at once sharing the Neural Engine
cd /Users/me/Projects/victris/accel
one() { target/release/batchplay livecmp arena-21 data/w128x64.s1.json data/w512x256.s1.json models/w128x64.s1 models/w512x256.s1 450 6 \
 s,today,1,plain b,today,1,plain s,ane,1,plain,256,64,2 b,ane,1,plain,128,32,2 b,ane,1,plain,256,64,2 b,ane,1,plain,512,128,2 b,gpu,1,plain,256,64,2; }
echo "alone"; one
echo "five at once"; for k in 1 2 3 4; do one > out/live4.$k.txt & done; one; wait
