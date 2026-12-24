#!/bin/sh
# lines a move with tree_pv_flow_few 0/256/512, each with and without tree_pv_flow_together 8, on network 90 and the next build's code, in shock-trooper's place beside the other live bots. Six ways a round, every other round the other way round
S=/private/tmp/claude-501/s/780094771699/scratchpad; V=/Volumes/Projects/victris; N=$V/data/scout-nets/isolation-c220-p200-a90; O=$S/mend/few.log; : > $O
cd /Volumes/Projects/victris-link/field-marshal; CARGO_BUILD_JOBS=4 taskpolicy -b nice -n 20 cargo build --release --locked -p victris-gpusearch --example speed > $S/mend/few-build.log 2>&1 || { echo "not built"; tail -5 $S/mend/few-build.log; exit 1; }
cp target/release/examples/speed $S/speed-few
python3 -I $S/quiet2.py; $V/data/bin/fleet stop shock-trooper --reason "timing of two settings in its place, about 25 minutes"
n=0; while [ $n -lt 60 ]; do pgrep -f "bot shock-trooper" >/dev/null || break; n=$((n+1)); sleep 5; done; date -u +"%T shock-trooper is off"
B=2w2048n512c31; A="$B,${B}f256,${B}f512,${B}t8,${B}t8f256,${B}t8f512"; R="${B}t8f512,${B}t8f256,${B}t8,${B}f512,${B}f256,$B"
for w in "$A" "$R" "$A" "$R"; do $S/speed-few $N 450 100 800000 30 $w 2>&1 | python3 -I $S/stamp.py >> $O; echo "$(date +%s).00 ROUND" >> $O; done
$V/data/bin/fleet resume shock-trooper; date -u +"%T shock-trooper resumed"; python3 -I $S/fewsum.py
