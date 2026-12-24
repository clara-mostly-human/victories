#!/bin/sh
# three whole games of the new build at its live settings, one a map, against the processor bot at 150 ms; no ladder, no token
D=/Volumes/Projects/victris; S=/private/tmp/claude-501/s/780094771699/scratchpad/short12
R=$1; cd $S && exec node duel-log.mjs --a $D/data/releases/$R/marshal --a-playbooks $D/fleet/playbooks/shock-trooper.v14.json --b $D/data/releases/r60-560bb83/marshal --b-playbooks $S/b.json --games ${2:-3} --seed ${3:-7} --max-load 100 --pause-file $S/none
