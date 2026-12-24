cd /Users/me/Projects/victris/race
for v in "g0 --mill-group 0" "c0 --mill-caps 0" "l0 --mill-listers 0" "g0c0 --mill-group 0 --mill-caps 0" "r0 --mill-rounds 0"; do set -- ${=v}; n=d1_$1; shift; QOS=25 ./at.sh $n 4 g5.txt d1.txt --mill-solves 1 "$@"; done; echo done > runs/d1s.done
