#!/bin/zsh
# run.sh THREADS MS POSITIONS : how many lines one live search does in MS on THREADS threads. About 9 x MS x POSITIONS / 1000 s.
cd "$(dirname "$0")"; t=${1:-4}; ms=${2:-450}; n=${3:-8}
S=w128x64.s1; L=w512x256.s1
sw_vers -productVersion; sysctl -n machdep.cpu.brand_string
echo "network alone, on the Neural Engine then the GPU"; for u in 0 1; do for m in $S $L; do ./batchplay read arena-21 $m.json models/$m $u; done; done
for m in $S $L; do
  ./batchplay live arena-21 $m.json today $t $ms $n
  ./batchplay live arena-21 $m.json ane $t $ms $n 256 48 2 models/$m
  ./batchplay live arena-21 $m.json ane $t $ms $n 512 96 2 models/$m
  ./batchplay live arena-21 $m.json gpu $t $ms $n 256 48 2
done
