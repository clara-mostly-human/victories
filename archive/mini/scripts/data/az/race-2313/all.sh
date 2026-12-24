#!/bin/zsh
R=/private/tmp/claude-501/s/934884134963/scratchpad/race
$R/run.sh gpu 540 8 --gpu 1 --gpu-backlog 1000000000000
$R/run.sh cpu 540 4
echo ALLDONE > $R/all.done
