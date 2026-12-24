#!/bin/sh
Q=/private/tmp/claude-501/s/780094771699/scratchpad/qm13; D=/Volumes/Projects/victris; cd $Q
one() { # name program playbooks map
  mkdir -p $Q/logs-$1-$4; sed "s#/qm13/logs#/qm13/logs-$1-$4#g" duel-log.mjs > duel-$1-$4.mjs
  node duel-$1-$4.mjs --a $2 --a-playbooks $Q/$3.json --b $D/data/releases/r60-560bb83/marshal --b-playbooks $Q/bit.json --games 2 --seed 73 --max-load 100 --pause-file $Q/none --map $4 > games-$1-$4.jsonl 2>&1
  date -u +"%T $1 $4"; cut -c1-260 games-$1-$4.jsonl
}
for m in columns-21 pillars-21; do
  one old $D/data/releases/r83-00434b5/marshal v16it $m
  one new $Q/marshal-new v16it $m
done
one again $D/data/releases/r83-00434b5/marshal v16it columns-21
one switch $Q/marshal-new v21it columns-21
