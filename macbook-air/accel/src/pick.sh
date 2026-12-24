cd /Users/me/Projects/victris/accel
for n in 7 8; do env NMAX=3500000 DEPTH=4 "$@" out/chance ../race/wavetree$n out/tree/wavetree$n | grep "need" | sed 's/.*a position needs/   needs/; s/positions by 0.*//' | tr '\n' ' '; done; echo " <- $@"
