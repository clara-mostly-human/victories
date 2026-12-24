#!/bin/zsh
# after the clock game: move quality at 1,024 under way, two and three cores against one core at 1,024
cd /Users/me/Projects/victris/split; until grep -q '^finished' out/fx-clock.txt; do sleep 5; done
./target/release/examples/cores columns-21 ../accel/scout/big/columns-21.json 150 3 300000 20000 1024:1 1024:2 1024:3 > out/cores2.txt 2>&1; echo rc $? >> out/cores2.txt
