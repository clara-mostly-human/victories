#!/bin/zsh
# run.sh SPEED NETS [WAY] [WAY OF THE SECOND], both with their full paths: one search alone, then two at once, each a program of its own; under a minute and a half
# SPEED: the example `speed` built from e75aee5 with groups.patch, then two-searches.patch (git apply), as cargo build --release -p victris-gpusearch --example speed
setopt NO_BG_NICE; cd ${0:h}; W=${3:-2w2048}; V=${4:-$W}
GPUSEARCH_LOG=alone.txt $1 $2 450 100 500000 8 $W 2> /dev/null | cut -c1-330
(GPUSEARCH_LOG=first.txt $1 $2 450 100 500000 8 $W 2> /dev/null | cut -c1-330 | sed 's/^/first: /') &
GPUSEARCH_LOG=second.txt $1 $2 450 100 500000 8 $V 2> /dev/null | cut -c1-330 | sed 's/^/second: /'; wait
python3 -I read.py alone.txt first.txt second.txt
