#!/bin/zsh
# run1.sh [MS] [POSITIONS] [COPIES]: one-thread live searches, side by side on the same positions; alone, then COPIES at once
cd "$(dirname "$0")"; ms=${1:-450}; n=${2:-6}; c=${3:-5}
sw_vers -productVersion; sysctl -n machdep.cpu.brand_string
one() { ./batchplay livecmp arena-21 w128x64.s1.json w512x256.s1.json models/w128x64.s1 models/w512x256.s1 $ms $n \
 s,today,1,plain b,today,1,plain s,ane,1,plain,256,64,2 b,ane,1,plain,256,64,2 b,ane,1,plain,512,128,2 b,ane,1,plain,1024,256,2 b,gpu,1,plain,256,64,2 b,gpu,1,plain,512,128,2; }
echo "alone"; one
echo "$c at once (one of them shown)"; for k in $(seq 2 $c); do one > /dev/null & done; one; wait
