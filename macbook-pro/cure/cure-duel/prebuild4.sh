#!/bin/bash
# prebuild.sh: the build step of games.sh alone, at the lowest priority, so that the training can go on meanwhile
S=/Users/me/Projects/victris/scratch; . $S/env.sh; cd $S/cure/cure-duel || exit 1; HERE=$PWD; T=$HERE/target; mkdir -p run
for who in old new; do [ -x $who/marshal ] && continue
  if [ $who = new ] && [ ! -e run/patched ]; then (cd src && patch -p2 < ../cure.patch) && touch run/patched || exit 1; fi
  if [ $who = old ] && [ -e run/patched ]; then echo "patched already"; exit 1; fi
  (cd src && CARGO_TARGET_DIR=$T nice -n 19 cargo build -j 3 --release --locked -p marshal -p victris-fleet --bin marshal --bin fleet) || exit 1
  mkdir -p $who/playbooks && sed "s|@NETS@|$HERE/nets|" playbook.json > $who/playbooks/default.json
  [ $who = old ] && cp $T/release/fleet fleet; cp $T/release/marshal $who/marshal; done; echo "prebuild over $(date +%T)"
