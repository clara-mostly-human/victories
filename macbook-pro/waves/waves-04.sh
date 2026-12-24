#!/bin/bash
# waves-04: the version with a step for each level and the ways up in w_back (b98b61aab), beside the 40 steps (5c7124fab), by turns; both
# move the store together on the GPU; then with the core moving it; then today's search
cd /Users/me/Projects/victris/scratch/waves; N=../live/nets
echo "M1 Max, 32 GPU cores, big 512x256 networks, room for 4 million positions, two waves out; $(date)"
echo; echo "== b98b61aab"; bin/waves-b98b $N 450 100 30 4096,8192 || echo "exit $?"
echo; echo "== 40 steps (5c7124fab and the store's move on the GPU)"; bin/waves-40steps $N 450 100 30 4096,8192 || echo "exit $?"
echo; echo "== b98b61aab, moves again"; WAVES_ONLY=moves bin/waves-b98b $N 450 100 30 4096,8192 || echo "exit $?"
echo; echo "== 40 steps, moves again"; WAVES_ONLY=moves bin/waves-40steps $N 450 100 30 4096,8192 || echo "exit $?"
echo; echo "== today's search, room for 1.2 million positions, GPUSEARCH_BUSY not set"; /Users/me/Projects/victris/scratch/waves/src40/field-marshal/target/release/examples/speed $N 450 100 1200000 30 2t8h128w2048n512
uptime
