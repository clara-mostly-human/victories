# full8.sh MAP NAME FORM SHARE: eleven tables, the 25 cases with both powered, the power-ups on the board
m=$1; x=$2
zsh /private/tmp/claude-502/s/621602841417/scratchpad/map8.sh $x-full-$m $m $3 --here 0.25 --running /Users/me/Projects/victris/movement-data/onepass/6/$m-$x --fine 16 --judge --out /Users/me/Projects/victris/movement-data/onepass/6/$m-$x-nobody.still
zsh /private/tmp/claude-502/s/621602841417/scratchpad/map8.sh $x-pads-$m $m $3 --here 0.25 --share $4 --pads /Users/me/Projects/victris/movement-data/onepass/6/$m-$x /Users/me/Projects/victris/movement-data/onepass/6/$m-$x-pads
zsh /private/tmp/claude-502/s/621602841417/scratchpad/map8.sh $x-both-$m $m $3 --here 0.25 --running /Users/me/Projects/victris/movement-data/onepass/6/$m-$x --both
