#!/bin/zsh
# two-timings.sh: at 6:30, one after the other: the list of settings for the mini (speed), and the Neural Engine beside the GPU
S=/private/tmp/claude-502/s/540789133633/scratchpad; R=/Users/me/Projects/victris/split; O=$R/out/two-timings.txt
export PATH=$HOME/.cargo/bin:$PATH CARGO_NET_OFFLINE=true
busy() { echo "## $(date +%H:%M:%S) $1: GPU $(ioreg -r -d 1 -c IOAccelerator | grep -o '"Device Utilization %"=[0-9]*' | head -1 | cut -d= -f2)% busy, load $(sysctl -n vm.loadavg)" >> $O; }
: > $O
while [ $(date +%H%M) -lt ${1:-0630} ]; do sleep 1; done
for i in 1 2 3; do busy "before the start"; sleep 1; done
cd $S/at-7a1fc5fa8/field-marshal/crates/gpusearch
$S/target-7a1fc5fa8/release/examples/speed $S/kit4/x/gpu-search-kit4 450 100 1200000 8 2w2048,2k0w2048,3k0w2048,2x1w2048,3,3n512,2w2048n512,2k0w2048n512 >> $O 2>&1; echo "exit $?" >> $O
busy "between"
cd $S/ne-out
for p in right 4 5 6; do sh neural-engine-check.sh $S/ne-repo $S/ne-kit/neural-engine-beside $p >> $O 2>&1; busy "after part $p"; done
echo "all done $(date +%H:%M:%S)" >> $O
