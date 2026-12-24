#!/bin/zsh
R=/private/tmp/claude-501/s/934884134963/scratchpad/race
while [ ! -e $R/all.done ]; do sleep 5; done
$R/sample.sh shared &
$R/run.sh shared 480 8 --gpu 1
touch /Volumes/Projects/victris/data/az/store-fill/race.done
echo done > $R/third.done
