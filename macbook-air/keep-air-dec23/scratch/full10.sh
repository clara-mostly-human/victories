# full9.sh MAP NAME FORM SHARE: eleven tables, the 25 cases with both powered, the power-ups on the board
export guns=guns10
m=$1; x=$2; D=/Users/me/Projects/victris/movement-data/onepass/8
zsh /private/tmp/claude-502/s/621602841417/scratchpad/map20.sh $x-full-$m $m $3 --here 0.25 --running $D/$m-$x --fine 16 --judge --out $D/$m-$x-nobody.still
zsh /private/tmp/claude-502/s/621602841417/scratchpad/map20.sh $x-pads-$m $m $3 --here 0.25 --share $4 --pads $D/$m-$x $D/$m-$x-pads
zsh /private/tmp/claude-502/s/621602841417/scratchpad/map20.sh $x-both-$m $m $3 --here 0.25 --running $D/$m-$x --both
