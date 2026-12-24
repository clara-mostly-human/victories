#!/bin/zsh
cd /private/tmp/claude-501/s/780094771699/scratchpad/split/split-speed; setopt NO_BG_NICE
N=w512x256.json; M=models/columns-21
{
sw_vers -productVersion; sysctl -n machdep.cpu.brand_string; uptime; date -u +%H:%M:%SZ
echo "== the chips alone, no search"; ./split raw $N $M
echo "== answers"; ./split same columns-21 $N $M 8 5000
echo "== one search (chip, lines under way, batch, batches out a chip, search cores)"
./split time columns-21 $N $M 450 8 g,512,128,2,1 a,512,128,2,1 b,512,128,2,1 b,512,64,2,1 g,1024,256,2,1 a,1024,256,2,1 b,1024,256,2,1 b,1024,128,2,1 g,512,128,2,2 b,512,128,2,2 b,1024,128,2,2
uptime; date -u +%H:%M:%SZ
} > result-part1.txt 2>&1
