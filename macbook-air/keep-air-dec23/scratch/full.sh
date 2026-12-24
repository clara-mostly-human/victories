# full.sh MAP: the eleven tables and the 25 cases with both powered
m=$1
zsh /private/tmp/claude-502/s/621602841417/scratchpad/map.sh full-$m $m seesfor:0.35 --running /Users/me/Projects/victris/movement-data/onepass/e/$m-5e --fine 16 --out /Users/me/Projects/victris/movement-data/onepass/e/$m-5e-nobody.still
zsh /private/tmp/claude-502/s/621602841417/scratchpad/map.sh both-$m $m seesfor:0.35 --running /Users/me/Projects/victris/movement-data/onepass/e/$m-5e --both
