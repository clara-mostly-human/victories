# hot31.sh MAP WEAPON..
m=$1; shift
for k in "$@"; do guns=guns11 zsh /private/tmp/claude-502/s/621602841417/scratchpad/map33.sh hot-$m-$k $m seesfor:0.35 --here 0.25 --weapons /Users/me/Projects/victris/movement-data/onepass/$m-guns11-dec23-weapons.f32 --each 1 --rounds 45 --fit /Users/me/Projects/victris/movement-data/onepass/$m-guns11-dec23-fit.f32 --hot $k /Users/me/Projects/victris/movement-data/onepass/8/$m-8e-nobody.still /Users/me/Projects/victris/movement-data/onepass/hot/$m; done
