S=/private/tmp/claude-502/s/621602841417/scratchpad; M=/Users/me/Projects/victris/movement-data/onepass; export guns=guns11
q(){ n=$1; m=$2; shift 2; (zsh $S/map49.sh $n $m seesfor:0.35 --here 0.25 --zone 380 --real --settled $M/8/$m-8e-nobody.still "$@"); echo "== $n $*"; grep "outside by\|we 1, they in\|we 2-3, they in" $S/$n.txt | cut -c1-330; }
q zr-a arena --pushes 0.21,0.21,0.29,0.39; q zr-a0 arena; q zr-a05 arena --lean 0.528; q zr-p pillars --pushes 0.21,0.21,0.29,0.39; q zr-p0 pillars;  q zr-c columns --pushes 0.21,0.21,0.29,0.39; q zr-c0 columns; echo ALL
