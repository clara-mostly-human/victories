S=/private/tmp/claude-502/s/621602841417/scratchpad; M=/Users/me/Projects/victris/movement-data/onepass; export guns=guns11
P=0.136,0.136,0.131,0.070
zsh $S/map51.sh zx-t columns seesfor:0.35 --here 0.25 --zone 236 --pushes $P --moves $S/mt/turns.jsonl $S/mt/zx.txt --even
zsh $S/map51.sh zx-t0 columns seesfor:0.35 --here 0.25 --zone 236 --moves $S/mt/turns.jsonl $S/mt/zx0.txt --even
q(){ n=$1; m=$2; shift 2; (zsh $S/map51.sh $n $m seesfor:0.35 --here 0.25 --zone 380 --real --settled $M/8/$m-8e-nobody.still "$@"); echo "== $n $*"; grep "outside by\|we 1, they in\|we 2-3, they in\|we inside, they inside" $S/$n.txt | cut -c1-330; }
for m in arena pillars columns; do q zx-$m $m --pushes $P; done; echo ALL
