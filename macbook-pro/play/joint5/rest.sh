#!/bin/bash
# after the pillars games: the columns games that were not played when the program ended at game 6013 (its pair's first game, 6012, comes again and is left out)
J=/Users/me/Projects/victris/scratch/play/joint5; S=/Users/me/Projects/victris/scratch; cd $J; . $S/env.sh; export NETS=$S/live/nets
while ! grep -q ' done$' go.log; do sleep 3; done
sh joint-games.sh $S/src-1f22 columns-21 3006 2 j16384t8 > columns-21-rest.out 2>&1; echo "$(date +%T) rest $(grep -c '^GAME' columns-21-rest.out)" >> go.log
