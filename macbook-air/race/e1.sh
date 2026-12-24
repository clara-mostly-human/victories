#!/bin/zsh
cd /Users/me/Projects/victris/race; rm -f runs/e1.done
i=0; for a in "--mill-group 8 --mill-caps 0" "--mill-group 0 --mill-caps 0" "--mill-group 8 --mill-caps 1" "--mill-group 8 --mill-caps 0 --mill-listers 0"; do i=$((i+1)); ./at.sh e1_$i 4 g5.txt e1.txt --mill-solves 1 --mill-trust 1000 ${=a}; done; echo done > runs/e1.done
