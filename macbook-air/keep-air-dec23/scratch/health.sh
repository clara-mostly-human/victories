# health.sh MAP: the health pads for what both are missing (0, 0.25 and 0.75 of the hp each)
for a in 0 0.25 0.75; do for b in 0 0.25 0.75; do
  [ $a$b = 00 ] || zsh /private/tmp/claude-502/s/621602841417/scratchpad/map12.sh h-$1-$a-$b $1 habit --here 0.25 --share habit --health --missing $a,$b --before 0 --pads /Users/me/Projects/victris/movement-data/onepass/6/$1-6h /Users/me/Projects/victris/movement-data/onepass/h/$1-$a-$b
done; done
